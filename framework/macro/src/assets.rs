use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;

use proc_macro2::TokenStream;
use quote::quote;
use sha2::Digest as _;
use sha2::Sha256;
use syn::parse::Parser as _;

struct Input {
    content_type: syn::Path,
    path: syn::Expr,
}

impl syn::parse::Parse for Input {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let content_type = input.parse()?;
        input.parse::<syn::Token![,]>()?;
        let path = input.parse()?;
        Ok(Self { content_type, path })
    }
}

pub enum AssetType {
    Scss,
    Other,
}

pub fn include(input: proc_macro::TokenStream, asset_type: AssetType) -> proc_macro::TokenStream {
    let result = syn::parse::<Input>(input).and_then(|input| {
        let path = PathBuf::from(string(&input.path)?);
        file(&path, asset_type, &input.content_type)
            .map_err(|error| syn::Error::new_spanned(input.path, error))
    });
    result.unwrap_or_else(syn::Error::into_compile_error).into()
}

pub fn include_dir(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let result = syn::parse::<Input>(input).and_then(|input| {
        let expr = &input.path;
        let path_string = string(expr)?;
        let mut path = PathBuf::new();
        for component in Path::new(&path_string) {
            let component = component.to_string_lossy();
            if let Some(variable) = component.strip_prefix('$') {
                path.push(
                    std::env::var(variable)
                        .map_err(|error| syn::Error::new_spanned(expr, error))?,
                );
            } else {
                path.push(component.as_ref());
            }
        }
        let mut files = Vec::new();
        directory(&path, &path, &input.content_type, &mut files)
            .map_err(|error| syn::Error::new_spanned(expr, error))?;
        Ok(quote! { &[#(#files),*] })
    });
    result.unwrap_or_else(syn::Error::into_compile_error).into()
}

// macro_rules! passes expressions such as concat!(env!(...), "/", concat!(...)).
// Evaluate those path expressions here before reading and compressing the file.
fn string(expr: &syn::Expr) -> syn::Result<String> {
    match expr {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(value),
            ..
        }) => Ok(value.value()),
        syn::Expr::Group(group) => string(&group.expr),
        syn::Expr::Paren(paren) => string(&paren.expr),
        syn::Expr::Macro(expr) if expr.mac.path.is_ident("concat") => {
            let args = syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated
                .parse2(expr.mac.tokens.clone())?;
            args.iter().map(string).collect()
        }
        syn::Expr::Macro(expr) if expr.mac.path.is_ident("env") => {
            let variable = syn::parse2::<syn::LitStr>(expr.mac.tokens.clone())?;
            std::env::var(variable.value()).map_err(|error| syn::Error::new_spanned(expr, error))
        }
        _ => Err(syn::Error::new_spanned(
            expr,
            "expected a string literal, concat! or env!",
        )),
    }
}

fn directory(
    root: &Path,
    path: &Path,
    content_type: &syn::Path,
    files: &mut Vec<TokenStream>,
) -> Result<(), String> {
    let mut entries = std::fs::read_dir(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            directory(root, &path, content_type, files)?;
        } else {
            let name = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            let full_path = path.to_str().unwrap();
            let content = file(&path, AssetType::Other, content_type)?;
            files.push(quote! { (#name, #full_path, #content) });
        }
    }
    Ok(())
}

fn file(
    path: &Path,
    asset_type: AssetType,
    content_type: &syn::Path,
) -> Result<TokenStream, String> {
    let bytes = match asset_type {
        AssetType::Scss => rsass::compile_scss_path(
            path,
            rsass::output::Format {
                style: rsass::output::Style::Compressed,
                precision: 10,
            },
        )
        .map_err(|error| format!("{}: {error}", path.display()))?,
        AssetType::Other => {
            std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?
        }
    };
    let compressed = compress(&bytes);
    let hash: String = Sha256::digest(&compressed)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let etag = format!("\"{hash}\"");
    let content = proc_macro2::Literal::byte_string(&compressed);
    let path = path.to_str().unwrap();
    Ok(quote! {{
        // Track the input without retaining an uncompressed copy in the binary.
        const _: &[u8] = include_bytes!(#path);
        static CONTENT: #content_type = #content_type {
            bytes: #content,
            etag: #etag,
        };
        &CONTENT
    }})
}

fn compress(bytes: &[u8]) -> Vec<u8> {
    let mut writer = zstd::stream::Encoder::new(Vec::new(), 22).unwrap();
    // RFC 9659 requires HTTP clients to support windows up to 8 MiB.
    writer.window_log(23).unwrap();
    writer
        .set_pledged_src_size(Some(bytes.len() as u64))
        .unwrap();
    writer.write_all(bytes).unwrap();
    writer.finish().unwrap()
}

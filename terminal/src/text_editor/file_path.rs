use std::ops::Deref;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use super::fsio::ROOT_BASE_PATH;
use crate::utils::more_path::MorePathRef as _;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
/* serde */
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FilePath<BASE, FILE = BASE> {
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "b"))]
    pub base: BASE,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "f"))]
    pub file: FILE,
}

impl<B: AsRef<Path>, F: AsRef<Path>> FilePath<B, F> {
    /// Resolve a decoded relative link against this file, without leaving the base folder.
    pub fn resolve_relative_link(&self, link: &Path) -> Option<PathBuf> {
        if link.is_absolute() {
            return None;
        }
        let file = self.file.as_ref().make_relative();
        let target = file.parent()?.join(link);
        let mut relative = PathBuf::new();
        for component in target.components() {
            match component {
                Component::Normal(name) => relative.push(name),
                Component::CurDir => (),
                Component::ParentDir if relative.pop() => (),
                _ => return None,
            }
        }
        Some(relative)
    }

    pub fn full_path(&self) -> PathBuf {
        let base = self.base.as_ref();
        let file = self.file.as_ref().make_relative();
        if base.is_absolute() {
            base.join(file)
        } else {
            ROOT_BASE_PATH.join(base).join(file)
        }
    }

    pub fn with_base_path<R>(&self, f: impl FnOnce(&Path) -> R) -> R {
        let base = self.base.as_ref();
        if base.is_absolute() {
            f(base)
        } else {
            f(&ROOT_BASE_PATH.join(base))
        }
    }
}

impl<B, F> FilePath<B, F> {
    pub fn as_ref(&self) -> FilePath<&B, &F> where {
        FilePath {
            base: &self.base,
            file: &self.file,
        }
    }
}

impl<B: Deref, F: Deref> FilePath<B, F> {
    pub fn as_deref(&self) -> FilePath<&B::Target, &F::Target> where {
        FilePath {
            base: &self.base,
            file: &self.file,
        }
    }
}

impl<T> FilePath<T> {
    pub fn map<U>(self, f: impl Fn(T) -> U) -> FilePath<U> {
        self.map2(&f, &f)
    }
}

impl<B, F> FilePath<B, F> {
    pub fn map2<BB, FF>(
        self,
        b: impl FnOnce(B) -> BB,
        f: impl FnOnce(F) -> FF,
    ) -> FilePath<BB, FF> {
        FilePath {
            base: b(self.base),
            file: f(self.file),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::FilePath;
    use crate::utils::more_path::MorePath;

    #[test]
    fn relative_links_stay_inside_base_folder() {
        let path = FilePath {
            base: "/project",
            file: "docs/guide.md",
        };
        for (link, expected) in [
            ("next.md", Some("docs/next.md")),
            (
                "../framework/terrazzo/README.md",
                Some("framework/terrazzo/README.md"),
            ),
            ("./nested/../next.md", Some("docs/next.md")),
            ("../../outside.md", None),
            ("/project/docs/next.md", None),
        ] {
            assert_eq!(
                path.resolve_relative_link(Path::new(link)).as_deref(),
                expected.map(Path::new),
                "{link}"
            );
        }
        let path = FilePath {
            base: "/project",
            file: "/README.md",
        };
        assert_eq!(
            path.resolve_relative_link(Path::new("framework/terrazzo/README.md"))
                .as_deref(),
            Some(Path::new("framework/terrazzo/README.md"))
        );
        assert!(
            path.resolve_relative_link(Path::new("../outside.md"))
                .is_none()
        );
    }

    #[test]
    fn full_path() {
        let actual = FilePath {
            base: "/",
            file: "/",
        }
        .full_path();
        assert_eq!(Path::new("/"), actual);
        assert_eq!("/", actual.to_owned_string());

        let actual = FilePath {
            base: "/a",
            file: "/b/",
        }
        .full_path();
        assert_eq!(Path::new("/a/b"), actual);
        assert_eq!("/a/b", actual.to_owned_string());

        let actual = FilePath {
            base: "a",
            file: "/b/",
        }
        .full_path();
        assert_eq!(Path::new("/a/b"), actual);
        assert_eq!("/a/b", actual.to_owned_string());

        let actual = FilePath {
            base: "a",
            file: "b",
        }
        .full_path();
        assert_eq!(Path::new("/a/b"), actual);
        assert_eq!("/a/b", actual.to_owned_string());
    }
}

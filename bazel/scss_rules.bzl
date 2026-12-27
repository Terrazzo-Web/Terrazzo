"""Rules for running Terrazzo SCSS CLI."""

def scss_rule(name, output, debug = False):
    debug_arg = " --debug" if debug else ""
    native.genrule(
        name = name,
        srcs = ["Cargo.toml"] +
               native.glob(["src/**/*.css"], allow_empty = True) +
               native.glob(["src/**/*.scss"]),
        outs = [output],
        cmd = """$(execpath //utils/css/cli){} $$(dirname $$(realpath $(execpath Cargo.toml))) --output-file $@""".format(debug_arg),
        tools = ["//utils/css/cli"],
    )

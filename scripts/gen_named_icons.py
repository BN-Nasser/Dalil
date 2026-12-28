#!/usr/bin/env python3
"""Generate the phase-B3 named file-type icons (original Dalil artwork).

Same sheet/fold/shadow system as the existing 127 named icons: one geometric
symbol + one color per type, no third-party logos, no icon fonts. The
extension tag is live text drawn by the app. Licensed with the project
under MIT (see assets/file-types/README.md).

Usage: python3 scripts/gen_named_icons.py
Writes assets/file-types/named/<name>.svg for each entry below and inserts
the filename/extension/include mappings into
crates/dalil/src/views/files/type_icons_named.rs (idempotent).
"""

import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAMED_DIR = ROOT / "assets" / "file-types" / "named"
RS_FILE = ROOT / "crates" / "dalil" / "src" / "views" / "files" / "type_icons_named.rs"

# (icon name, color, extensions, exact file names)
ICONS = [
    ("fortran", "#734F96", ["f90", "f95", "for"], []),
    ("pascal", "#E3C565", ["pas", "pp"], []),
    ("ada", "#02A88C", ["adb", "ads"], []),
    ("dlang", "#B03931", ["d"], []),
    ("ocaml", "#EC6813", ["ml", "mli"], []),
    ("fsharp", "#378BBA", ["fs", "fsx"], []),
    ("visualbasic", "#945DB7", ["vb", "vbs"], []),
    ("cobol", "#005CA5", ["cbl", "cob"], []),
    ("lisp", "#3FB68B", ["lisp", "cl"], []),
    ("scheme", "#1E4AEC", ["scm"], []),
    ("racket", "#9F1D20", ["rkt"], []),
    ("prolog", "#74283C", ["prolog"], []),
    ("solidity", "#363636", ["sol"], []),
    ("move-lang", "#4A90D9", ["move"], []),
    ("cairo-lang", "#FF4A48", ["cairo"], []),
    ("vyper", "#3776AB", ["vy"], []),
    ("hack", "#878787", ["hack"], [".hhconfig"]),
    ("idris", "#B30000", ["idr"], []),
    ("agda", "#315665", ["agda"], []),
    ("gleam", "#FFAFF3", ["gleam"], []),
    ("elm", "#60B5CC", ["elm"], []),
    ("purescript", "#14161A", ["purs"], []),
    ("rescript", "#E6484F", ["res", "resi"], []),
    ("reason", "#DD4B39", ["re", "rei"], []),
    ("vala", "#7239B3", ["vala", "vapi"], []),
    ("chapel", "#5B8DB8", ["chpl"], []),
    ("odin", "#3882D2", ["odin"], []),
    ("vlang", "#5D87BF", ["v"], []),
    ("verilog", "#7B83C4", ["sv", "svh", "vh"], []),
    ("vhdl", "#8E94B8", ["vhd", "vhdl"], []),
    ("tcl", "#C9A227", ["tcl"], []),
    ("awk", "#1E90FF", ["awk"], []),
    ("sed", "#64B5F6", ["sed"], []),
    ("jq", "#C7254E", ["jq"], []),
    ("graphql", "#E10098", ["graphql", "gql"], []),
    ("protobuf", "#4285F4", ["proto"], []),
    ("thrift", "#DE2910", ["thrift"], []),
    ("avro", "#3B6EA5", ["avsc"], []),
    ("prisma", "#2D3748", ["prisma"], []),
    ("hcl", "#7B42BC", ["hcl"], []),
    ("pulumi", "#8A3391", [], ["Pulumi.yaml"]),
    ("vagrant", "#1563FF", [], ["Vagrantfile"]),
    ("jenkins", "#D24939", [], ["Jenkinsfile"]),
    ("gitlab", "#FC6D26", [], [".gitlab-ci.yml"]),
    ("travis", "#3EAAAF", [], [".travis.yml"]),
    ("azure-pipelines", "#0078D4", [], ["azure-pipelines.yml"]),
    ("bitbucket", "#0052CC", [], ["bitbucket-pipelines.yml"]),
    ("helm", "#0F1689", [], ["Chart.yaml"]),
    ("kustomize", "#326CE5", [], ["kustomization.yaml", "kustomization.yml"]),
    ("skaffold", "#2E7D32", [], ["skaffold.yaml"]),
    ("bazel", "#43A047", ["bazel", "bzl"], ["BUILD", "BUILD.bazel", "WORKSPACE"]),
    ("buck", "#5E35B1", [], ["BUCK", "TARGETS"]),
    ("pants", "#FF6F00", [], ["pants.toml"]),
    ("meson", "#0072C6", [], ["meson.build", "meson_options.txt"]),
    ("ninja", "#1A1A1A", ["ninja"], ["build.ninja"]),
    ("scons", "#8D6E63", [], ["SConstruct", "SConscript"]),
    ("premake", "#FF8F00", [], ["premake5.lua"]),
    ("conan", "#6699CB", [], ["conanfile.txt", "conanfile.py"]),
    ("vcpkg", "#2E7DB2", [], ["vcpkg.json"]),
    ("pipenv", "#B8860B", [], ["Pipfile.lock"]),
    ("uv", "#DE5FE9", [], ["uv.lock"]),
    ("pdm", "#8B5CF6", [], ["pdm.lock"]),
    ("hatch", "#EC4899", [], ["hatch.toml"]),
    ("deno", "#2E7D6B", [], ["deno.json", "deno.jsonc", "deno.lock"]),
    ("bun", "#C9A86A", ["bun"], ["bun.lockb", "bunfig.toml"]),
    ("pnpm", "#F69220", [], ["pnpm-workspace.yaml"]),
    ("yarn", "#2C8EBB", [], [".yarnrc.yml"]),
    ("turborepo", "#FF1E56", [], ["turbo.json"]),
    ("nx", "#143055", [], ["nx.json"]),
    ("lerna", "#9333EA", [], ["lerna.json"]),
    ("rush", "#00A4EF", [], ["rush.json"]),
    ("electron", "#47848F", [], [".electronrc", "electron-builder.yml"]),
    ("tauri", "#24C8DB", [], ["tauri.conf.json"]),
    ("capacitor", "#119EFF", [], ["capacitor.config.ts", "capacitor.config.json"]),
    ("ionic", "#3880FF", [], ["ionic.config.json"]),
    ("nativescript", "#65ADF1", [], ["nativescript.config.ts"]),
    ("dotnet", "#512BD4", ["csproj", "fsproj", "vbproj", "sln"], []),
    ("nuget", "#004880", [], ["packages.config", "nuget.config"]),
    ("sbt", "#DE3423", ["sbt"], ["build.sbt"]),
    ("stack-haskell", "#5E5086", [], ["stack.yaml"]),
    ("cabal", "#8E44AD", ["cabal"], ["cabal.project"]),
    ("opam", "#ED7109", ["opam"], []),
    ("dune", "#D98E04", [], ["dune", "dune-project"]),
    ("nix", "#5277C3", ["nix"], ["flake.nix", "shell.nix", "default.nix"]),
    ("guix", "#C9A227", [], ["guix.scm"]),
    ("homebrew", "#B8860B", [], ["Brewfile"]),
    ("asdf", "#8B5CF6", [], [".tool-versions"]),
    ("mise", "#7C3AED", [], ["mise.toml", ".mise.toml"]),
    ("direnv", "#2ECC71", [], [".envrc"]),
    ("editorconfig", "#9E9E9E", [], [".editorconfig"]),
    ("precommit", "#C98A04", [], [".pre-commit-config.yaml"]),
    ("commitlint", "#374151", [], ["commitlint.config.js"]),
    ("stylelint", "#263238", [], [".stylelintrc.json", "stylelint.config.js"]),
    ("tailwind", "#06B6D4", [], ["tailwind.config.js", "tailwind.config.ts"]),
    ("postcss", "#DD3A0A", [], ["postcss.config.js"]),
    ("rollup", "#EC4A3F", [], ["rollup.config.js"]),
    ("parcel", "#C99700", [], [".parcelrc"]),
    ("esbuild", "#D9A400", [], ["esbuild.mjs"]),
    ("swc", "#D9A400", [], [".swcrc"]),
    ("cypress", "#3FA37C", [], ["cypress.config.ts", "cypress.config.js"]),
    ("playwright", "#2EAD33", [], ["playwright.config.ts", "playwright.config.js"]),
    ("jest", "#C21325", [], ["jest.config.js", "jest.config.ts"]),
    ("vitest", "#729B1B", [], ["vitest.config.ts", "vitest.config.js"]),
    ("mocha", "#8D6748", [], [".mocharc.json", ".mocharc.yml"]),
    ("karma", "#3FA37C", [], ["karma.conf.js"]),
    ("puppeteer", "#40B5A4", [], ["puppeteer.config.js"]),
    ("selenium", "#43B02A", ["side"], []),
    ("postman", "#FF6C37", ["postman"], ["postman_collection.json"]),
    ("insomnia", "#4000BF", ["insomnia"], []),
    ("rest-client", "#FF8C00", ["http", "rest"], []),
    ("swagger", "#5FA31C", [], ["swagger.json", "openapi.yaml", "openapi.json"]),
    ("image-webp", "#3FA7A3", ["webp"], []),
    ("image-avif", "#5E60CE", ["avif"], []),
    ("image-heic", "#E07B00", ["heic", "heif"], []),
    ("image-tiff", "#4FA8C9", ["tif", "tiff"], []),
    ("image-bmp", "#7FB3C8", ["bmp"], []),
    ("image-ico", "#5B8DB8", ["ico", "cur"], []),
    ("raw-photo", "#6C757D", ["cr2", "nef", "arw", "dng"], []),
    ("sketch", "#D9A400", ["sketch"], []),
    ("adobe-xd", "#D81B9A", ["xd"], []),
    ("gimp", "#5C5543", ["xcf"], []),
    ("krita", "#3DAEE9", ["kra"], []),
    ("clipstudio", "#1E90FF", ["clip"], []),
    ("procreate", "#374151", ["procreate"], []),
    ("affinity", "#7E57C2", ["afphoto", "afdesign", "afpub"], []),
    ("coreldraw", "#39B54A", ["cdr"], []),
    ("fusion360", "#F58220", ["f3d"], []),
    ("solidworks", "#D32F2F", ["sldprt", "sldasm"], []),
    ("inventor", "#E65100", ["ipt", "iam"], []),
    ("revit", "#186BFF", ["rvt", "rfa"], []),
    ("sketchup", "#E72B2D", ["skp"], []),
    ("rhino", "#801818", ["3dm"], []),
    ("maya", "#37A5CC", ["ma", "mb"], []),
    ("cinema4d", "#2B3A8F", ["c4d"], []),
    ("houdini", "#FF4713", ["hip", "hipnc"], []),
    ("zbrush", "#374151", ["ztl", "zpr"], []),
    ("substance", "#1B1B1B", ["spp", "sbsar"], []),
    ("unreal", "#3B4371", ["uasset", "umap", "uproject"], []),
    ("gamemaker", "#374151", ["yyp"], []),
    ("rpgmaker", "#FF6B35", ["rvdata2"], []),
    ("renpy", "#E85D5D", ["rpy"], []),
    ("twine", "#4395D1", ["tw", "twee"], []),
    ("ink-story", "#374151", ["ink"], []),
    ("yarn-spinner", "#D9A400", ["yarn"], []),
    ("terraform-state", "#5C4EE5", ["tfstate"], []),
    ("docker-bake", "#2496ED", [], ["docker-bake.hcl", "docker-bake.json"]),
]

# Geometric symbols, rotated deterministically. Centered ~(64,57) on the
# 120-unit canvas, clear of the folded corner and the extension tag.
SYMBOLS = [
    '<circle cx="64" cy="57" r="17" fill="none" stroke="{c}" stroke-width="9" stroke-dasharray="7 6"/><circle cx="64" cy="57" r="6" fill="{c}"/>',
    '<path d="M64 36l20 21-20 21-20-21z" fill="{c}"/>',
    '<path d="M64 34l22 42H42z" fill="{c}"/>',
    '<rect x="44" y="40" width="9" height="34" rx="3" fill="{c}"/><rect x="59" y="48" width="9" height="26" rx="3" fill="{c}"/><rect x="74" y="36" width="9" height="38" rx="3" fill="{c}"/>',
    '<path d="M52 40h24v10h10v14H76v10H52V64H42V50h10z" fill="{c}"/>',
    '<path d="M64 34l19 11v24l-19 11-19-11V45z" fill="none" stroke="{c}" stroke-width="8"/>',
    '<path d="M40 66c8-16 16-16 24 0s16 16 24 0" fill="none" stroke="{c}" stroke-width="8" stroke-linecap="round"/>',
    '<rect x="42" y="38" width="18" height="18" rx="3" fill="{c}"/><rect x="68" y="38" width="18" height="18" rx="3" fill="{c}" opacity=".55"/><rect x="42" y="64" width="18" height="18" rx="3" fill="{c}" opacity=".55"/><rect x="68" y="64" width="18" height="18" rx="3" fill="{c}"/>',
    '<path d="M70 32L46 62h14l-6 22 26-32H65z" fill="{c}"/>',
    '<circle cx="54" cy="50" r="14" fill="{c}"/><circle cx="76" cy="66" r="14" fill="{c}" opacity=".55"/>',
    '<path d="M42 74V44l22 16 22-16v30" fill="none" stroke="{c}" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/>',
    '<rect x="42" y="42" width="44" height="30" rx="6" fill="none" stroke="{c}" stroke-width="8"/><circle cx="64" cy="57" r="6" fill="{c}"/>',
]

TEMPLATE = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="4 2 120 120" width="120" height="120">'
    '<defs><linearGradient id="tile" x2="0" y2="1"><stop stop-color="{c}"/>'
    '<stop offset="1" stop-color="{c}"/></linearGradient>'
    '<linearGradient id="paper" x2="0" y2="1"><stop stop-color="#FFFFFF"/>'
    '<stop offset="1" stop-color="#EFEDF5"/></linearGradient>'
    '<filter id="lift" x="-20%" y="-20%" width="140%" height="150%">'
    '<feDropShadow dx="0" dy="1.5" stdDeviation="1.5" flood-color="#05060D" flood-opacity=".3"/>'
    '</filter></defs>'
    '<path d="M31 4h49l26 26v79a9 9 0 0 1-9 9H31a9 9 0 0 1-9-9V13a9 9 0 0 1 9-9z" '
    'fill="url(#paper)" filter="url(#lift)"/>'
    '<path d="M31 4h49l26 26v79a9 9 0 0 1-9 9H31a9 9 0 0 1-9-9V13a9 9 0 0 1 9-9z" '
    'fill="none" stroke="#1B1D30" stroke-opacity=".16" stroke-width="1.5"/>'
    "{symbol}"
    '<path d="M80 4l26 26H88a8 8 0 0 1-8-8z" fill="url(#tile)"/>'
    "</svg>\n"
)


def main() -> None:
    assert len(ICONS) == 146, len(ICONS)
    names = [icon[0] for icon in ICONS]
    assert len(set(names)) == len(names), "duplicate icon names"
    rs = RS_FILE.read_text()
    existing_exts = set(re.findall(r'^\s+"([^"]+)" => Some\("', rs, re.M))
    # First match block is file names, second extensions; both share the
    # pattern, so check extensions against every existing key conservatively
    # only for the extension block.
    ext_block = rs.split("let icon = by_file", 1)[1].split("_ => None", 1)[0]
    existing_exts = set(re.findall(r'"([^"]+)" => Some', ext_block))
    new_exts = [ext for _, _, exts, _ in ICONS for ext in exts]
    assert len(set(new_exts)) == len(new_exts), "duplicate new extensions"
    clash = existing_exts & set(new_exts)
    assert not clash, f"extensions already mapped: {clash}"

    for index, (name, color, _exts, _files) in enumerate(ICONS):
        symbol = SYMBOLS[index % len(SYMBOLS)].format(c=color)
        svg = TEMPLATE.format(c=color, symbol=symbol)
        (NAMED_DIR / f"{name}.svg").write_text(svg)

    if '"fortran" =>' not in rs:
        by_file = "".join(
            f'        "{file}" => Some("{name}"),\n'
            for name, _c, _e, files in ICONS
            for file in files
        )
        rs = rs.replace("        _ => None,\n    };", by_file + "        _ => None,\n    };", 1)
        by_ext = "".join(
            f'        "{ext}" => Some("{name}"),\n'
            for name, _c, exts, _f in ICONS
            for ext in exts
        )
        rs = rs.replace("        _ => None,\n    })?;", by_ext + "        _ => None,\n    })?;", 1)
        includes = "".join(
            f'        "{name}" => include_str!(concat!("../../../../../assets/file-types/named/", "{name}", ".svg")),\n'
            for name, _c, _e, _f in ICONS
        )
        rs = rs.replace(
            "        _ => return None,", includes + "        _ => return None,", 1
        )
        rs = rs.replace(
            "pub(crate) const NAMED_ICON_COUNT: usize = 127;",
            "pub(crate) const NAMED_ICON_COUNT: usize = 273;",
        )
        RS_FILE.write_text(rs)
    total = len(list(NAMED_DIR.glob("*.svg")))
    print(f"named icons: {total} (28 category + {total} named = {28 + total} drawings)")


if __name__ == "__main__":
    main()

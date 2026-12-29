// @generated named file-type icons (original Dalil art, see assets/file-types/README.md)
pub(crate) fn named_icon(name: &str, ext: Option<&str>) -> Option<(&'static str, &'static str)> {
    let by_file = match name {
        "Cargo.toml" => Some("rust"),
        "Cargo.lock" => Some("rust"),
        "requirements.txt" => Some("python"),
        "pyproject.toml" => Some("python"),
        "Pipfile" => Some("python"),
        "package.json" => Some("javascript"),
        "tsconfig.json" => Some("typescript"),
        "build.gradle" => Some("java"),
        "go.mod" => Some("go"),
        "go.sum" => Some("go"),
        "Gemfile" => Some("ruby"),
        "Rakefile" => Some("ruby"),
        "README.md" => Some("markdown"),
        "Dockerfile" => Some("docker"),
        "docker-compose.yml" => Some("docker"),
        "docker-compose.yaml" => Some("docker"),
        ".dockerignore" => Some("docker"),
        ".gitignore" => Some("git"),
        ".gitattributes" => Some("git"),
        ".gitmodules" => Some("git"),
        "package-lock.json" => Some("npm"),
        "yarn.lock" => Some("npm"),
        "pnpm-lock.yaml" => Some("npm"),
        "manage.py" => Some("django"),
        "Gemfile.lock" => Some("rails"),
        "pubspec.yaml" => Some("flutter"),
        ".vimrc" => Some("vim"),
        "init.vim" => Some("vim"),
        "project.godot" => Some("godot"),
        "LICENSE" => Some("license"),
        "LICENSE.md" => Some("license"),
        "COPYING" => Some("license"),
        "Makefile" => Some("makefile"),
        "makefile" => Some("makefile"),
        "CMakeLists.txt" => Some("makefile"),
        "pom.xml" => Some("maven"),
        "webpack.config.js" => Some("webpack"),
        "vite.config.ts" => Some("vite"),
        "vite.config.js" => Some("vite"),
        ".babelrc" => Some("babel"),
        "babel.config.js" => Some("babel"),
        ".eslintrc" => Some("eslint"),
        "eslint.config.js" => Some("eslint"),
        ".prettierrc" => Some("prettier"),
        "prettier.config.js" => Some("prettier"),
        "nginx.conf" => Some("nginx"),
        ".htaccess" => Some("apache"),
        ".env" => Some("env-file"),
        ".hhconfig" => Some("hack"),
        "Pulumi.yaml" => Some("pulumi"),
        "Vagrantfile" => Some("vagrant"),
        "Jenkinsfile" => Some("jenkins"),
        ".gitlab-ci.yml" => Some("gitlab"),
        ".travis.yml" => Some("travis"),
        "azure-pipelines.yml" => Some("azure-pipelines"),
        "bitbucket-pipelines.yml" => Some("bitbucket"),
        "Chart.yaml" => Some("helm"),
        "kustomization.yaml" => Some("kustomize"),
        "kustomization.yml" => Some("kustomize"),
        "skaffold.yaml" => Some("skaffold"),
        "BUILD" => Some("bazel"),
        "BUILD.bazel" => Some("bazel"),
        "WORKSPACE" => Some("bazel"),
        "BUCK" => Some("buck"),
        "TARGETS" => Some("buck"),
        "pants.toml" => Some("pants"),
        "meson.build" => Some("meson"),
        "meson_options.txt" => Some("meson"),
        "build.ninja" => Some("ninja"),
        "SConstruct" => Some("scons"),
        "SConscript" => Some("scons"),
        "premake5.lua" => Some("premake"),
        "conanfile.txt" => Some("conan"),
        "conanfile.py" => Some("conan"),
        "vcpkg.json" => Some("vcpkg"),
        "Pipfile.lock" => Some("pipenv"),
        "uv.lock" => Some("uv"),
        "pdm.lock" => Some("pdm"),
        "hatch.toml" => Some("hatch"),
        "deno.json" => Some("deno"),
        "deno.jsonc" => Some("deno"),
        "deno.lock" => Some("deno"),
        "bun.lockb" => Some("bun"),
        "bunfig.toml" => Some("bun"),
        "pnpm-workspace.yaml" => Some("pnpm"),
        ".yarnrc.yml" => Some("yarn"),
        "turbo.json" => Some("turborepo"),
        "nx.json" => Some("nx"),
        "lerna.json" => Some("lerna"),
        "rush.json" => Some("rush"),
        ".electronrc" => Some("electron"),
        "electron-builder.yml" => Some("electron"),
        "tauri.conf.json" => Some("tauri"),
        "capacitor.config.ts" => Some("capacitor"),
        "capacitor.config.json" => Some("capacitor"),
        "ionic.config.json" => Some("ionic"),
        "nativescript.config.ts" => Some("nativescript"),
        "packages.config" => Some("nuget"),
        "nuget.config" => Some("nuget"),
        "build.sbt" => Some("sbt"),
        "stack.yaml" => Some("stack-haskell"),
        "cabal.project" => Some("cabal"),
        "dune" => Some("dune"),
        "dune-project" => Some("dune"),
        "flake.nix" => Some("nix"),
        "shell.nix" => Some("nix"),
        "default.nix" => Some("nix"),
        "guix.scm" => Some("guix"),
        "Brewfile" => Some("homebrew"),
        ".tool-versions" => Some("asdf"),
        "mise.toml" => Some("mise"),
        ".mise.toml" => Some("mise"),
        ".envrc" => Some("direnv"),
        ".editorconfig" => Some("editorconfig"),
        ".pre-commit-config.yaml" => Some("precommit"),
        "commitlint.config.js" => Some("commitlint"),
        ".stylelintrc.json" => Some("stylelint"),
        "stylelint.config.js" => Some("stylelint"),
        "tailwind.config.js" => Some("tailwind"),
        "tailwind.config.ts" => Some("tailwind"),
        "postcss.config.js" => Some("postcss"),
        "rollup.config.js" => Some("rollup"),
        ".parcelrc" => Some("parcel"),
        "esbuild.mjs" => Some("esbuild"),
        ".swcrc" => Some("swc"),
        "cypress.config.ts" => Some("cypress"),
        "cypress.config.js" => Some("cypress"),
        "playwright.config.ts" => Some("playwright"),
        "playwright.config.js" => Some("playwright"),
        "jest.config.js" => Some("jest"),
        "jest.config.ts" => Some("jest"),
        "vitest.config.ts" => Some("vitest"),
        "vitest.config.js" => Some("vitest"),
        ".mocharc.json" => Some("mocha"),
        ".mocharc.yml" => Some("mocha"),
        "karma.conf.js" => Some("karma"),
        "puppeteer.config.js" => Some("puppeteer"),
        "postman_collection.json" => Some("postman"),
        "swagger.json" => Some("swagger"),
        "openapi.yaml" => Some("swagger"),
        "openapi.json" => Some("swagger"),
        "docker-bake.hcl" => Some("docker-bake"),
        "docker-bake.json" => Some("docker-bake"),
        _ => None,
    };
    let icon = by_file.or_else(|| match ext? {
        "rs" => Some("rust"),
        "py" => Some("python"),
        "pyw" => Some("python"),
        "pyi" => Some("python"),
        "js" => Some("javascript"),
        "mjs" => Some("javascript"),
        "cjs" => Some("javascript"),
        "ts" => Some("typescript"),
        "mts" => Some("typescript"),
        "cts" => Some("typescript"),
        "jsx" => Some("react"),
        "tsx" => Some("react"),
        "vue" => Some("vue"),
        "svelte" => Some("svelte"),
        "java" => Some("java"),
        "jar" => Some("java"),
        "class" => Some("java"),
        "kt" => Some("kotlin"),
        "kts" => Some("kotlin"),
        "swift" => Some("swift"),
        "go" => Some("go"),
        "rb" => Some("ruby"),
        "erb" => Some("ruby"),
        "php" => Some("php"),
        "c" => Some("c"),
        "h" => Some("c"),
        "cpp" => Some("cpp"),
        "cxx" => Some("cpp"),
        "cc" => Some("cpp"),
        "hpp" => Some("cpp"),
        "hh" => Some("cpp"),
        "cs" => Some("csharp"),
        "csx" => Some("csharp"),
        "html" => Some("html"),
        "htm" => Some("html"),
        "css" => Some("css"),
        "scss" => Some("css"),
        "sass" => Some("css"),
        "less" => Some("css"),
        "json" => Some("json"),
        "jsonc" => Some("json"),
        "json5" => Some("json"),
        "yaml" => Some("yaml"),
        "yml" => Some("yaml"),
        "toml" => Some("toml"),
        "xml" => Some("xml"),
        "xsd" => Some("xml"),
        "xsl" => Some("xml"),
        "md" => Some("markdown"),
        "markdown" => Some("markdown"),
        "mdx" => Some("markdown"),
        "sql" => Some("sql"),
        "sh" => Some("shell"),
        "bash" => Some("shell"),
        "zsh" => Some("shell"),
        "fish" => Some("shell"),
        "ps1" => Some("powershell"),
        "psm1" => Some("powershell"),
        "dockerfile" => Some("docker"),
        "gitignore" => Some("git"),
        "gitattributes" => Some("git"),
        "node" => Some("node"),
        "dart" => Some("flutter"),
        "apk" => Some("android"),
        "aab" => Some("android"),
        "deb" => Some("linux"),
        "rpm" => Some("linux"),
        "appimage" => Some("linux"),
        "snap" => Some("linux"),
        "exe" => Some("windows"),
        "msi" => Some("windows"),
        "dll" => Some("windows"),
        "dmg" => Some("macos"),
        "pkg" => Some("macos"),
        "app" => Some("macos"),
        "vim" => Some("vim"),
        "unity" => Some("unity"),
        "prefab" => Some("unity"),
        "blend" => Some("blender"),
        "tscn" => Some("godot"),
        "tres" => Some("godot"),
        "fig" => Some("figma"),
        "psd" => Some("photoshop"),
        "psb" => Some("photoshop"),
        "ai" => Some("illustrator"),
        "eps" => Some("illustrator"),
        "prproj" => Some("premiere"),
        "aep" => Some("aftereffects"),
        "mysql" => Some("mysql"),
        "pgsql" => Some("postgres"),
        "sqlite" => Some("sqlite"),
        "sqlite3" => Some("sqlite"),
        "db" => Some("sqlite"),
        "mongodb" => Some("mongodb"),
        "redis" => Some("redis"),
        "ipynb" => Some("jupyter"),
        "pt" => Some("pytorch"),
        "pth" => Some("pytorch"),
        "zip" => Some("archive-zip"),
        "tar" => Some("archive-tar"),
        "tgz" => Some("archive-tar"),
        "7z" => Some("archive-7z"),
        "rar" => Some("archive-rar"),
        "pdf" => Some("pdf-red"),
        "doc" => Some("word"),
        "docx" => Some("word"),
        "odt" => Some("word"),
        "xls" => Some("excel"),
        "xlsx" => Some("excel"),
        "ods" => Some("excel"),
        "csv" => Some("excel"),
        "ppt" => Some("powerpoint"),
        "pptx" => Some("powerpoint"),
        "odp" => Some("powerpoint"),
        "epub" => Some("ebook"),
        "mobi" => Some("ebook"),
        "azw3" => Some("ebook"),
        "mp3" => Some("audio-mp3"),
        "flac" => Some("audio-flac"),
        "mp4" => Some("video-mp4"),
        "m4v" => Some("video-mp4"),
        "mkv" => Some("video-mkv"),
        "png" => Some("image-png"),
        "jpg" => Some("image-jpg"),
        "jpeg" => Some("image-jpg"),
        "svg" => Some("image-svg"),
        "gif" => Some("image-gif"),
        "ttf" => Some("font-ttf"),
        "otf" => Some("font-ttf"),
        "woff" => Some("font-ttf"),
        "woff2" => Some("font-ttf"),
        "pem" => Some("key-ssh"),
        "key" => Some("key-ssh"),
        "pub" => Some("key-ssh"),
        "crt" => Some("certificate"),
        "cer" => Some("certificate"),
        "p12" => Some("certificate"),
        "pfx" => Some("certificate"),
        "iso" => Some("iso"),
        "img" => Some("iso"),
        "torrent" => Some("torrent"),
        "srt" => Some("subtitle"),
        "vtt" => Some("subtitle"),
        "ass" => Some("subtitle"),
        "ics" => Some("calendar-ics"),
        "vcf" => Some("contact-vcf"),
        "eml" => Some("mail-eml"),
        "msg" => Some("mail-eml"),
        "stl" => Some("model-3d"),
        "obj" => Some("model-3d"),
        "fbx" => Some("model-3d"),
        "gltf" => Some("model-3d"),
        "glb" => Some("model-3d"),
        "dwg" => Some("cad"),
        "dxf" => Some("cad"),
        "step" => Some("cad"),
        "stp" => Some("cad"),
        "gpx" => Some("gis"),
        "kml" => Some("gis"),
        "geojson" => Some("gis"),
        "shp" => Some("gis"),
        "bak" => Some("backup"),
        "backup" => Some("backup"),
        "old" => Some("backup"),
        "log" => Some("log"),
        "ini" => Some("config"),
        "cfg" => Some("config"),
        "conf" => Some("config"),
        "config" => Some("config"),
        "env" => Some("config"),
        "cmake" => Some("cmake"),
        "gradle" => Some("gradle"),
        "tf" => Some("terraform"),
        "tfvars" => Some("terraform"),
        "ansible" => Some("ansible"),
        "k8s" => Some("kubernetes"),
        "lock" => Some("lockfile"),
        "test" => Some("test"),
        "spec" => Some("test"),
        "parquet" => Some("dataset"),
        "arrow" => Some("dataset"),
        "feather" => Some("dataset"),
        "h5" => Some("dataset"),
        "hdf5" => Some("dataset"),
        "onnx" => Some("weights"),
        "safetensors" => Some("weights"),
        "gguf" => Some("weights"),
        "bin" => Some("weights"),
        "wasm" => Some("wasm"),
        "asm" => Some("assembly"),
        "s" => Some("assembly"),
        "lua" => Some("lua"),
        "pl" => Some("perl"),
        "pm" => Some("perl"),
        "hs" => Some("haskell"),
        "lhs" => Some("haskell"),
        "scala" => Some("scala"),
        "sc" => Some("scala"),
        "ex" => Some("elixir"),
        "exs" => Some("elixir"),
        "erl" => Some("erlang"),
        "hrl" => Some("erlang"),
        "clj" => Some("clojure"),
        "cljs" => Some("clojure"),
        "r" => Some("r-lang"),
        "rmd" => Some("r-lang"),
        "m" => Some("matlab"),
        "mat" => Some("matlab"),
        "jl" => Some("julia"),
        "zig" => Some("zig"),
        "nim" => Some("nim"),
        "cr" => Some("crystal"),
        "groovy" => Some("groovy"),
        "gvy" => Some("groovy"),
        "mm" => Some("objectivec"),
        "f90" => Some("fortran"),
        "f95" => Some("fortran"),
        "for" => Some("fortran"),
        "pas" => Some("pascal"),
        "pp" => Some("pascal"),
        "adb" => Some("ada"),
        "ads" => Some("ada"),
        "d" => Some("dlang"),
        "ml" => Some("ocaml"),
        "mli" => Some("ocaml"),
        "fs" => Some("fsharp"),
        "fsx" => Some("fsharp"),
        "vb" => Some("visualbasic"),
        "vbs" => Some("visualbasic"),
        "cbl" => Some("cobol"),
        "cob" => Some("cobol"),
        "lisp" => Some("lisp"),
        "cl" => Some("lisp"),
        "scm" => Some("scheme"),
        "rkt" => Some("racket"),
        "prolog" => Some("prolog"),
        "sol" => Some("solidity"),
        "move" => Some("move-lang"),
        "cairo" => Some("cairo-lang"),
        "vy" => Some("vyper"),
        "hack" => Some("hack"),
        "idr" => Some("idris"),
        "agda" => Some("agda"),
        "gleam" => Some("gleam"),
        "elm" => Some("elm"),
        "purs" => Some("purescript"),
        "res" => Some("rescript"),
        "resi" => Some("rescript"),
        "re" => Some("reason"),
        "rei" => Some("reason"),
        "vala" => Some("vala"),
        "vapi" => Some("vala"),
        "chpl" => Some("chapel"),
        "odin" => Some("odin"),
        "v" => Some("vlang"),
        "sv" => Some("verilog"),
        "svh" => Some("verilog"),
        "vh" => Some("verilog"),
        "vhd" => Some("vhdl"),
        "vhdl" => Some("vhdl"),
        "tcl" => Some("tcl"),
        "awk" => Some("awk"),
        "sed" => Some("sed"),
        "jq" => Some("jq"),
        "graphql" => Some("graphql"),
        "gql" => Some("graphql"),
        "proto" => Some("protobuf"),
        "thrift" => Some("thrift"),
        "avsc" => Some("avro"),
        "prisma" => Some("prisma"),
        "hcl" => Some("hcl"),
        "bazel" => Some("bazel"),
        "bzl" => Some("bazel"),
        "ninja" => Some("ninja"),
        "bun" => Some("bun"),
        "csproj" => Some("dotnet"),
        "fsproj" => Some("dotnet"),
        "vbproj" => Some("dotnet"),
        "sln" => Some("dotnet"),
        "sbt" => Some("sbt"),
        "cabal" => Some("cabal"),
        "opam" => Some("opam"),
        "nix" => Some("nix"),
        "side" => Some("selenium"),
        "postman" => Some("postman"),
        "insomnia" => Some("insomnia"),
        "http" => Some("rest-client"),
        "rest" => Some("rest-client"),
        "webp" => Some("image-webp"),
        "avif" => Some("image-avif"),
        "heic" => Some("image-heic"),
        "heif" => Some("image-heic"),
        "tif" => Some("image-tiff"),
        "tiff" => Some("image-tiff"),
        "bmp" => Some("image-bmp"),
        "ico" => Some("image-ico"),
        "cur" => Some("image-ico"),
        "cr2" => Some("raw-photo"),
        "nef" => Some("raw-photo"),
        "arw" => Some("raw-photo"),
        "dng" => Some("raw-photo"),
        "sketch" => Some("sketch"),
        "xd" => Some("adobe-xd"),
        "xcf" => Some("gimp"),
        "kra" => Some("krita"),
        "clip" => Some("clipstudio"),
        "procreate" => Some("procreate"),
        "afphoto" => Some("affinity"),
        "afdesign" => Some("affinity"),
        "afpub" => Some("affinity"),
        "cdr" => Some("coreldraw"),
        "f3d" => Some("fusion360"),
        "sldprt" => Some("solidworks"),
        "sldasm" => Some("solidworks"),
        "ipt" => Some("inventor"),
        "iam" => Some("inventor"),
        "rvt" => Some("revit"),
        "rfa" => Some("revit"),
        "skp" => Some("sketchup"),
        "3dm" => Some("rhino"),
        "ma" => Some("maya"),
        "mb" => Some("maya"),
        "c4d" => Some("cinema4d"),
        "hip" => Some("houdini"),
        "hipnc" => Some("houdini"),
        "ztl" => Some("zbrush"),
        "zpr" => Some("zbrush"),
        "spp" => Some("substance"),
        "sbsar" => Some("substance"),
        "uasset" => Some("unreal"),
        "umap" => Some("unreal"),
        "uproject" => Some("unreal"),
        "yyp" => Some("gamemaker"),
        "rvdata2" => Some("rpgmaker"),
        "rpy" => Some("renpy"),
        "tw" => Some("twine"),
        "twee" => Some("twine"),
        "ink" => Some("ink-story"),
        "yarn" => Some("yarn-spinner"),
        "tfstate" => Some("terraform-state"),
        _ => None,
    })?;
    let svg = match icon {
        "rust" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rust",
            ".svg"
        )),
        "python" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "python",
            ".svg"
        )),
        "javascript" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "javascript",
            ".svg"
        )),
        "typescript" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "typescript",
            ".svg"
        )),
        "react" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "react",
            ".svg"
        )),
        "vue" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vue",
            ".svg"
        )),
        "svelte" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "svelte",
            ".svg"
        )),
        "java" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "java",
            ".svg"
        )),
        "kotlin" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "kotlin",
            ".svg"
        )),
        "swift" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "swift",
            ".svg"
        )),
        "go" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "go",
            ".svg"
        )),
        "ruby" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ruby",
            ".svg"
        )),
        "php" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "php",
            ".svg"
        )),
        "c" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "c",
            ".svg"
        )),
        "cpp" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cpp",
            ".svg"
        )),
        "csharp" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "csharp",
            ".svg"
        )),
        "html" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "html",
            ".svg"
        )),
        "css" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "css",
            ".svg"
        )),
        "json" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "json",
            ".svg"
        )),
        "yaml" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "yaml",
            ".svg"
        )),
        "toml" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "toml",
            ".svg"
        )),
        "xml" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "xml",
            ".svg"
        )),
        "markdown" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "markdown",
            ".svg"
        )),
        "sql" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "sql",
            ".svg"
        )),
        "shell" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "shell",
            ".svg"
        )),
        "powershell" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "powershell",
            ".svg"
        )),
        "docker" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "docker",
            ".svg"
        )),
        "git" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "git",
            ".svg"
        )),
        "npm" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "npm",
            ".svg"
        )),
        "node" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "node",
            ".svg"
        )),
        "django" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "django",
            ".svg"
        )),
        "rails" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rails",
            ".svg"
        )),
        "flutter" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "flutter",
            ".svg"
        )),
        "android" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "android",
            ".svg"
        )),
        "linux" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "linux",
            ".svg"
        )),
        "windows" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "windows",
            ".svg"
        )),
        "macos" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "macos",
            ".svg"
        )),
        "ubuntu" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ubuntu",
            ".svg"
        )),
        "vscode" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vscode",
            ".svg"
        )),
        "vim" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vim",
            ".svg"
        )),
        "unity" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "unity",
            ".svg"
        )),
        "blender" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "blender",
            ".svg"
        )),
        "godot" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "godot",
            ".svg"
        )),
        "figma" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "figma",
            ".svg"
        )),
        "photoshop" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "photoshop",
            ".svg"
        )),
        "illustrator" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "illustrator",
            ".svg"
        )),
        "premiere" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "premiere",
            ".svg"
        )),
        "aftereffects" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "aftereffects",
            ".svg"
        )),
        "mysql" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "mysql",
            ".svg"
        )),
        "postgres" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "postgres",
            ".svg"
        )),
        "sqlite" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "sqlite",
            ".svg"
        )),
        "mongodb" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "mongodb",
            ".svg"
        )),
        "redis" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "redis",
            ".svg"
        )),
        "jupyter" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "jupyter",
            ".svg"
        )),
        "tensorflow" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "tensorflow",
            ".svg"
        )),
        "pytorch" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pytorch",
            ".svg"
        )),
        "archive-zip" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "archive-zip",
            ".svg"
        )),
        "archive-tar" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "archive-tar",
            ".svg"
        )),
        "archive-7z" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "archive-7z",
            ".svg"
        )),
        "archive-rar" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "archive-rar",
            ".svg"
        )),
        "pdf-red" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pdf-red",
            ".svg"
        )),
        "word" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "word",
            ".svg"
        )),
        "excel" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "excel",
            ".svg"
        )),
        "powerpoint" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "powerpoint",
            ".svg"
        )),
        "ebook" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ebook",
            ".svg"
        )),
        "audio-mp3" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "audio-mp3",
            ".svg"
        )),
        "audio-flac" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "audio-flac",
            ".svg"
        )),
        "video-mp4" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "video-mp4",
            ".svg"
        )),
        "video-mkv" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "video-mkv",
            ".svg"
        )),
        "image-png" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-png",
            ".svg"
        )),
        "image-jpg" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-jpg",
            ".svg"
        )),
        "image-svg" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-svg",
            ".svg"
        )),
        "image-gif" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-gif",
            ".svg"
        )),
        "font-ttf" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "font-ttf",
            ".svg"
        )),
        "key-ssh" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "key-ssh",
            ".svg"
        )),
        "certificate" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "certificate",
            ".svg"
        )),
        "iso" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "iso",
            ".svg"
        )),
        "torrent" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "torrent",
            ".svg"
        )),
        "subtitle" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "subtitle",
            ".svg"
        )),
        "calendar-ics" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "calendar-ics",
            ".svg"
        )),
        "contact-vcf" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "contact-vcf",
            ".svg"
        )),
        "mail-eml" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "mail-eml",
            ".svg"
        )),
        "model-3d" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "model-3d",
            ".svg"
        )),
        "cad" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cad",
            ".svg"
        )),
        "gis" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "gis",
            ".svg"
        )),
        "backup" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "backup",
            ".svg"
        )),
        "log" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "log",
            ".svg"
        )),
        "config" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "config",
            ".svg"
        )),
        "license" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "license",
            ".svg"
        )),
        "makefile" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "makefile",
            ".svg"
        )),
        "cmake" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cmake",
            ".svg"
        )),
        "gradle" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "gradle",
            ".svg"
        )),
        "maven" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "maven",
            ".svg"
        )),
        "webpack" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "webpack",
            ".svg"
        )),
        "vite" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vite",
            ".svg"
        )),
        "babel" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "babel",
            ".svg"
        )),
        "eslint" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "eslint",
            ".svg"
        )),
        "prettier" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "prettier",
            ".svg"
        )),
        "terraform" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "terraform",
            ".svg"
        )),
        "ansible" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ansible",
            ".svg"
        )),
        "kubernetes" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "kubernetes",
            ".svg"
        )),
        "nginx" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "nginx",
            ".svg"
        )),
        "apache" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "apache",
            ".svg"
        )),
        "env-file" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "env-file",
            ".svg"
        )),
        "lockfile" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "lockfile",
            ".svg"
        )),
        "test" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "test",
            ".svg"
        )),
        "snapshot" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "snapshot",
            ".svg"
        )),
        "dataset" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "dataset",
            ".svg"
        )),
        "weights" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "weights",
            ".svg"
        )),
        "wasm" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "wasm",
            ".svg"
        )),
        "assembly" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "assembly",
            ".svg"
        )),
        "lua" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "lua",
            ".svg"
        )),
        "perl" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "perl",
            ".svg"
        )),
        "haskell" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "haskell",
            ".svg"
        )),
        "scala" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "scala",
            ".svg"
        )),
        "elixir" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "elixir",
            ".svg"
        )),
        "erlang" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "erlang",
            ".svg"
        )),
        "clojure" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "clojure",
            ".svg"
        )),
        "r-lang" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "r-lang",
            ".svg"
        )),
        "matlab" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "matlab",
            ".svg"
        )),
        "julia" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "julia",
            ".svg"
        )),
        "zig" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "zig",
            ".svg"
        )),
        "nim" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "nim",
            ".svg"
        )),
        "crystal" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "crystal",
            ".svg"
        )),
        "dart" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "dart",
            ".svg"
        )),
        "groovy" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "groovy",
            ".svg"
        )),
        "objectivec" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "objectivec",
            ".svg"
        )),
        "fortran" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "fortran",
            ".svg"
        )),
        "pascal" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pascal",
            ".svg"
        )),
        "ada" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ada",
            ".svg"
        )),
        "dlang" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "dlang",
            ".svg"
        )),
        "ocaml" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ocaml",
            ".svg"
        )),
        "fsharp" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "fsharp",
            ".svg"
        )),
        "visualbasic" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "visualbasic",
            ".svg"
        )),
        "cobol" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cobol",
            ".svg"
        )),
        "lisp" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "lisp",
            ".svg"
        )),
        "scheme" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "scheme",
            ".svg"
        )),
        "racket" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "racket",
            ".svg"
        )),
        "prolog" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "prolog",
            ".svg"
        )),
        "solidity" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "solidity",
            ".svg"
        )),
        "move-lang" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "move-lang",
            ".svg"
        )),
        "cairo-lang" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cairo-lang",
            ".svg"
        )),
        "vyper" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vyper",
            ".svg"
        )),
        "hack" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "hack",
            ".svg"
        )),
        "idris" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "idris",
            ".svg"
        )),
        "agda" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "agda",
            ".svg"
        )),
        "gleam" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "gleam",
            ".svg"
        )),
        "elm" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "elm",
            ".svg"
        )),
        "purescript" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "purescript",
            ".svg"
        )),
        "rescript" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rescript",
            ".svg"
        )),
        "reason" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "reason",
            ".svg"
        )),
        "vala" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vala",
            ".svg"
        )),
        "chapel" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "chapel",
            ".svg"
        )),
        "odin" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "odin",
            ".svg"
        )),
        "vlang" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vlang",
            ".svg"
        )),
        "verilog" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "verilog",
            ".svg"
        )),
        "vhdl" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vhdl",
            ".svg"
        )),
        "tcl" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "tcl",
            ".svg"
        )),
        "awk" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "awk",
            ".svg"
        )),
        "sed" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "sed",
            ".svg"
        )),
        "jq" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "jq",
            ".svg"
        )),
        "graphql" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "graphql",
            ".svg"
        )),
        "protobuf" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "protobuf",
            ".svg"
        )),
        "thrift" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "thrift",
            ".svg"
        )),
        "avro" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "avro",
            ".svg"
        )),
        "prisma" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "prisma",
            ".svg"
        )),
        "hcl" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "hcl",
            ".svg"
        )),
        "pulumi" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pulumi",
            ".svg"
        )),
        "vagrant" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vagrant",
            ".svg"
        )),
        "jenkins" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "jenkins",
            ".svg"
        )),
        "gitlab" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "gitlab",
            ".svg"
        )),
        "travis" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "travis",
            ".svg"
        )),
        "azure-pipelines" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "azure-pipelines",
            ".svg"
        )),
        "bitbucket" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "bitbucket",
            ".svg"
        )),
        "helm" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "helm",
            ".svg"
        )),
        "kustomize" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "kustomize",
            ".svg"
        )),
        "skaffold" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "skaffold",
            ".svg"
        )),
        "bazel" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "bazel",
            ".svg"
        )),
        "buck" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "buck",
            ".svg"
        )),
        "pants" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pants",
            ".svg"
        )),
        "meson" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "meson",
            ".svg"
        )),
        "ninja" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ninja",
            ".svg"
        )),
        "scons" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "scons",
            ".svg"
        )),
        "premake" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "premake",
            ".svg"
        )),
        "conan" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "conan",
            ".svg"
        )),
        "vcpkg" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vcpkg",
            ".svg"
        )),
        "pipenv" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pipenv",
            ".svg"
        )),
        "uv" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "uv",
            ".svg"
        )),
        "pdm" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pdm",
            ".svg"
        )),
        "hatch" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "hatch",
            ".svg"
        )),
        "deno" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "deno",
            ".svg"
        )),
        "bun" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "bun",
            ".svg"
        )),
        "pnpm" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "pnpm",
            ".svg"
        )),
        "yarn" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "yarn",
            ".svg"
        )),
        "turborepo" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "turborepo",
            ".svg"
        )),
        "nx" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "nx",
            ".svg"
        )),
        "lerna" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "lerna",
            ".svg"
        )),
        "rush" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rush",
            ".svg"
        )),
        "electron" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "electron",
            ".svg"
        )),
        "tauri" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "tauri",
            ".svg"
        )),
        "capacitor" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "capacitor",
            ".svg"
        )),
        "ionic" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ionic",
            ".svg"
        )),
        "nativescript" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "nativescript",
            ".svg"
        )),
        "dotnet" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "dotnet",
            ".svg"
        )),
        "nuget" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "nuget",
            ".svg"
        )),
        "sbt" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "sbt",
            ".svg"
        )),
        "stack-haskell" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "stack-haskell",
            ".svg"
        )),
        "cabal" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cabal",
            ".svg"
        )),
        "opam" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "opam",
            ".svg"
        )),
        "dune" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "dune",
            ".svg"
        )),
        "nix" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "nix",
            ".svg"
        )),
        "guix" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "guix",
            ".svg"
        )),
        "homebrew" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "homebrew",
            ".svg"
        )),
        "asdf" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "asdf",
            ".svg"
        )),
        "mise" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "mise",
            ".svg"
        )),
        "direnv" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "direnv",
            ".svg"
        )),
        "editorconfig" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "editorconfig",
            ".svg"
        )),
        "precommit" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "precommit",
            ".svg"
        )),
        "commitlint" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "commitlint",
            ".svg"
        )),
        "stylelint" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "stylelint",
            ".svg"
        )),
        "tailwind" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "tailwind",
            ".svg"
        )),
        "postcss" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "postcss",
            ".svg"
        )),
        "rollup" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rollup",
            ".svg"
        )),
        "parcel" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "parcel",
            ".svg"
        )),
        "esbuild" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "esbuild",
            ".svg"
        )),
        "swc" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "swc",
            ".svg"
        )),
        "cypress" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cypress",
            ".svg"
        )),
        "playwright" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "playwright",
            ".svg"
        )),
        "jest" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "jest",
            ".svg"
        )),
        "vitest" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "vitest",
            ".svg"
        )),
        "mocha" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "mocha",
            ".svg"
        )),
        "karma" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "karma",
            ".svg"
        )),
        "puppeteer" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "puppeteer",
            ".svg"
        )),
        "selenium" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "selenium",
            ".svg"
        )),
        "postman" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "postman",
            ".svg"
        )),
        "insomnia" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "insomnia",
            ".svg"
        )),
        "rest-client" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rest-client",
            ".svg"
        )),
        "swagger" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "swagger",
            ".svg"
        )),
        "image-webp" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-webp",
            ".svg"
        )),
        "image-avif" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-avif",
            ".svg"
        )),
        "image-heic" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-heic",
            ".svg"
        )),
        "image-tiff" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-tiff",
            ".svg"
        )),
        "image-bmp" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-bmp",
            ".svg"
        )),
        "image-ico" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "image-ico",
            ".svg"
        )),
        "raw-photo" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "raw-photo",
            ".svg"
        )),
        "sketch" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "sketch",
            ".svg"
        )),
        "adobe-xd" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "adobe-xd",
            ".svg"
        )),
        "gimp" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "gimp",
            ".svg"
        )),
        "krita" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "krita",
            ".svg"
        )),
        "clipstudio" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "clipstudio",
            ".svg"
        )),
        "procreate" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "procreate",
            ".svg"
        )),
        "affinity" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "affinity",
            ".svg"
        )),
        "coreldraw" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "coreldraw",
            ".svg"
        )),
        "fusion360" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "fusion360",
            ".svg"
        )),
        "solidworks" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "solidworks",
            ".svg"
        )),
        "inventor" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "inventor",
            ".svg"
        )),
        "revit" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "revit",
            ".svg"
        )),
        "sketchup" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "sketchup",
            ".svg"
        )),
        "rhino" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rhino",
            ".svg"
        )),
        "maya" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "maya",
            ".svg"
        )),
        "cinema4d" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "cinema4d",
            ".svg"
        )),
        "houdini" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "houdini",
            ".svg"
        )),
        "zbrush" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "zbrush",
            ".svg"
        )),
        "substance" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "substance",
            ".svg"
        )),
        "unreal" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "unreal",
            ".svg"
        )),
        "gamemaker" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "gamemaker",
            ".svg"
        )),
        "rpgmaker" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "rpgmaker",
            ".svg"
        )),
        "renpy" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "renpy",
            ".svg"
        )),
        "twine" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "twine",
            ".svg"
        )),
        "ink-story" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "ink-story",
            ".svg"
        )),
        "yarn-spinner" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "yarn-spinner",
            ".svg"
        )),
        "terraform-state" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "terraform-state",
            ".svg"
        )),
        "docker-bake" => include_str!(concat!(
            "../../../../../assets/file-types/named/",
            "docker-bake",
            ".svg"
        )),
        _ => return None,
    };
    Some((icon, svg))
}
#[cfg(test)]
pub(crate) const NAMED_ICON_COUNT: usize = 273;

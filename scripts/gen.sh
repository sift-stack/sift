#!/usr/bin/env bash

# TODO: This is not maintainable. Each language should have their own build process now that
# libraries are being built on top of protobuf generated code.

cleanup() {
  printf "\x1b[?25h"
  if [[ -d ./tmp ]]; then
    rm -rf "$TMP_DIR"
  fi
}

trap cleanup EXIT INT

SUPPORTED_LANGS=(go python rust)
TMP_DIR="tmp"
BUF_CONF="protos/buf.yaml"
OUTPUT_PROTOS="${TMP_DIR}/protos"
# First buf release that reads v2 templates, like rust/crates/sift_rs/buf.gen.yaml.
MIN_BUF_VERSION="1.32.0"

USAGE=$(cat<<EOT
Compile protocol buffers into supported target languages.

Supported languages: ${SUPPORTED_LANGS[@]}

Usage: gen [LANGS ...]

Arguments:
  <LANGS>...     The languages to generate code for; generates code for all languages if omitted

Options:
  -h, --help     Print help
EOT)

for arg in ${@}; do
  if [[ "$arg" == "-h" || "$arg" == "--help" ]]; then
    echo "$USAGE"
    exit 0
  fi
done

err_and_exit() {
  echo "$1" >&2
  exit 1
}

gen_python_modules() {
  local python_gen_dir="python/gen"
  local python_lib="python/lib"
  local sift_py="python/lib/sift_py"
  local sift_grafana="python/lib/sift_grafana"

  if [[ ! -d "$python_gen_dir" ]]; then
    mkdir -p "$python_gen_dir" || err_and_exit "Failed to create '$python_gen_dir' directory."
  fi

  printf "Generating python modules... "
  for dir in $(find "$python_gen_dir" -type d); do
    local init_py="$dir/__init__.py"

    if [[ ! -f "$init_py" ]]; then
      touch "$init_py"
    fi
  done

  # copy over generated python code
  for sub_dir in $(ls -l $python_gen_dir | grep "^d" | awk '{ print $9 }'); do
    rm -rf $python_lib/$sub_dir # remove old
    mv $python_gen_dir/$sub_dir $python_lib # copy in new
  done

  rm -rf "${python_lib}/__init__.py"
  touch "${python_lib}/sift/py.typed"
  if [[ -d "$python_gen_dir" ]]; then
    rm -rf "$python_gen_dir"
  fi

  echo "ok"
}

gen_protos() {
  printf "\x1b[?25l"
  mkdir -p "$TMP_DIR"
  mkdir -p "$OUTPUT_PROTOS"
  buf mod update protos
  buf export protos --output="$OUTPUT_PROTOS" --config="$BUF_CONF"

  local langs=( "${@}" )

  if (( ${#langs[@]} == 0 )); then
    langs=( "${SUPPORTED_LANGS[@]}" )
  fi

  local python_gen=false

  for lang in ${langs[@]}; do
    printf "Compiling protocol buffers for $lang... "
    if [[ "$lang" == "rust" ]]; then
      # Clean old generated files to avoid stale code
      if [[ -d "$lang/crates/sift_rs/src/gen" ]]; then
        rm -rf "$lang/crates/sift_rs/src/gen"
      fi
      buf generate "$OUTPUT_PROTOS" --template "$lang/crates/sift_rs/buf.gen.yaml" --output "$lang/crates/sift_rs" --path "$OUTPUT_PROTOS/sift" \
        || err_and_exit "failed"
    elif [[ "$lang" == "go" ]]; then
      # Clean old generated files to avoid stale code. Keep go/gen/staticcheck.conf.
      if [[ -d "$lang/gen" ]]; then
        find "$lang/gen" -name '*.go' -delete
      fi
      buf generate "$OUTPUT_PROTOS" --template "$lang/buf.gen.yaml" --output "$lang" \
        || err_and_exit "failed"
    else
      buf generate "$OUTPUT_PROTOS" --template "$lang/buf.gen.yaml" --output "$lang" --path "$OUTPUT_PROTOS/sift" \
        || err_and_exit "failed"
    fi
    echo "ok"

    if [[ "$lang" == "python" ]]; then
      python_gen=true
    fi
  done

  if [[ "$python_gen" == true ]]; then
    gen_python_modules
  fi
}

if [[ ! -f $(which buf) ]]; then
  err_and_exit "Missing 'buf' command. Make sure it is installed and in the path."
fi

BUF_VERSION=$(buf --version)
if [[ $(printf '%s\n' "$MIN_BUF_VERSION" "$BUF_VERSION" | sort -V | head -n 1) != "$MIN_BUF_VERSION" ]]; then
  err_and_exit "buf $BUF_VERSION at $(which buf) is too old. Need $MIN_BUF_VERSION or newer."
fi

if [[ ! -d protos ]]; then
  err_and_exit "Missing 'protos' directory in root of project."
fi

if [[ ! -f "protos/buf.yaml" ]]; then
  err_and_exit "Missing 'buf.yaml' in 'protos' directory."
fi

for lang in ${SUPPORTED_LANGS[@]}; do
  if [[ ! -d "$lang" ]]; then
    err_and_exit "Missing '$lang' directory in root of project."
  fi
done

gen_protos ${@}

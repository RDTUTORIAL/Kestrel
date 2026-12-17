#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$PATH:/usr/sbin:/sbin"
source tools/terminal.sh

usage() {
    echo 'Usage: ./install.sh [--lang id|en] [--check | --list | --help]'
    say 'Tanpa opsi, periksa laptop dan pasang hanya komponen yang belum ada.' \
        'Without options, check this laptop and install only missing components.'
}

if [[ ${1-} == --lang ]]; then
    case ${2-} in
        id|en) language=$2; shift 2 ;;
        *) usage >&2; exit 2 ;;
    esac
fi
if (( $# > 1 )); then usage >&2; exit 2; fi
case ${1-} in
    --list) list_models ;;
    --check) run_installer / check ;;
    -h|--help) usage ;;
    '') run_installer / ;;
    *) usage >&2; exit 2 ;;
esac

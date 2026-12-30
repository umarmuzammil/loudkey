#!/bin/sh
# get_model.sh [lang or pack ...] - download model packs into models/ (not kept in git).
#   ./scripts/get_model.sh          english pack + vad + paragrapher
#   ./scripts/get_model.sh en hi    add the hindi/marathi/urdu pack
python3 "$(dirname "$0")/get_model.py" "$@"

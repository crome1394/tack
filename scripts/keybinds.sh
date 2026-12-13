#!/usr/bin/env bash
# keybinds.sh: Tack's capture keys for a desktop.
#
#   keybinds.sh list                     the keys, one "MODS|KEY|ARGS|what" per line
#   keybinds.sh hyprland TACK [lua|conf] print lines for a Hyprland config
#   keybinds.sh cosmic-add FILE TACK     add the keys to COSMIC's custom shortcuts
#   keybinds.sh cosmic-remove FILE       take them out again
#   keybinds.sh cosmic-version           the shortcuts format COSMIC uses (v1, …)
#
# COSMIC keeps custom shortcuts in a RON map,
# ~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom, where a
# custom key replaces the default one (Print → the COSMIC screenshot tool).
# Tack's entries sit between "// tack: begin" and "// tack: end" so they
# can be removed. A key already in the file is left alone and reported.
# The file is backed up to FILE.bak before a change. Only format v1 is
# known: for a newer COSMIC the installer lists the keys instead of
# writing a file COSMIC would not read.

set -euo pipefail

# MODS (space separated, COSMIC names) | key | tack arguments | what
KEYS='|Print|capture smart both|Screenshot: region or window, save and copy
Shift|Print|capture region copy|Screenshot: region, copy only
Super|Print|capture region edit|Screenshot: region, save and open in Tack
Super Shift|Print|capture screen copy|Screenshot: focused monitor, copy only
Alt|Print|capture window copy|Screenshot: pick a window, copy only
Super Alt|comma|capture last|Edit the latest screenshot
Ctrl|Print|ocr|Read a region'"'"'s text (OCR) and copy it'

die() { echo "keybinds.sh: $*" >&2; exit 1; }

# A binding as "Mod,Mod|key", modifiers sorted, so spacing, trailing
# commas, and order in the file don't matter.
bind_id() {
  local list mods
  read -ra list <<<"${1//,/ }"
  mods=""
  if ((${#list[@]})); then
    mods=$(printf '%s\n' "${list[@]}" | sort | paste -sd, -)
  fi
  printf '%s|%s\n' "$mods" "$2"
}

# Every binding in a RON shortcuts file, as bind_id lines.
file_binds() {
  tr -d ' \t\n\r' <"$1" |
    { grep -o 'modifiers:\[[^]]*\],key:"[^"]*"' || true; } |
    sed -E 's/modifiers:\[([^]]*)\],key:"([^"]*)"/\1 \2/' |
    while read -r m k; do
      [[ -n $k ]] || { k=$m; m=""; }
      bind_id "$m" "$k"
    done
}

hyprland() {
  local tack=$1 style=${2:-lua} mods key args what hmods
  while IFS='|' read -r mods key args what; do
    hmods=$(tr '[:lower:]' '[:upper:]' <<<"$mods" | sed 's/CTRL/CTRL/; s/ / + /g')
    if [[ $style == lua ]]; then
      printf 'hl.bind("%s", hl.dsp.exec_cmd("%s %s")) --#Capture# %s\n' \
        "${hmods:+$hmods + }$key" "$tack" "$args" "$what"
    else
      printf 'bind = %s, %s, exec, %s %s  # %s\n' "${hmods// + / }" "$key" "$tack" "$args" "$what"
    fi
  done <<<"$KEYS"
}

cosmic_remove() {
  local file=$1
  [[ -f $file ]] || return 0
  grep -q '// tack: begin' "$file" || return 0
  cp -- "$file" "$file.bak"
  sed -i '/\/\/ tack: begin/,/\/\/ tack: end/d' "$file"
}

cosmic_add() {
  local file=$1 tack=$2 taken="" body="" skipped=() mods key args what m
  [[ $tack == /* && $tack != *'"'* ]] || die "the tack path must be absolute, without quotes"
  mkdir -p -- "$(dirname -- "$file")"
  cosmic_remove "$file"
  [[ -f $file ]] && taken=$(file_binds "$file")
  while IFS='|' read -r mods key args what; do
    if grep -qxF -- "$(bind_id "$mods" "$key")" <<<"$taken"; then
      skipped+=("${mods:+${mods// /+}+}$key")
      continue
    fi
    body+="    // $what"$'\n'"    ("$'\n'"        modifiers: ["
    for m in $mods; do body+="$m, "; done
    body="${body%, }],"$'\n'"        key: \"$key\","$'\n'"    ): Spawn(\"$tack $args\"),"$'\n'
  done <<<"$KEYS"
  [[ -n $body ]] || { printf 'skipped %s\n' "${skipped[@]}"; return 0; }
  body="    // tack: begin"$'\n'"$body    // tack: end"$'\n'

  local text=""
  [[ -f $file ]] && text=$(cat -- "$file")
  if [[ -z ${text//[[:space:]]/} ]]; then
    printf '{\n%s}\n' "$body" >"$file.tmp"
  else
    [[ -f $file.bak ]] || cp -- "$file" "$file.bak"
    # Everything before the map's last "}", then a comma if the last entry
    # has none, then Tack's entries.
    local head=${text%\}*}
    [[ $head != "$text" ]] || die "$file is not a RON map; add the keys in COSMIC Settings"
    head=$(sed -e :a -e '/^\n*$/{$d;N;ba' -e '}' <<<"$head")
    head=${head%"${head##*[![:space:]]}"}
    [[ $head == *'{' || $head == *',' ]] || head+=","
    printf '%s\n%s}\n' "$head" "$body" >"$file.tmp"
  fi
  mv -- "$file.tmp" "$file"
  ((${#skipped[@]} == 0)) || printf 'skipped %s\n' "${skipped[@]}"
}

# The newest vN folder of COSMIC's shortcut defaults (installed with
# COSMIC, so it follows updates), else of the user's config, else v1.
cosmic_version() {
  local base=com.system76.CosmicSettings.Shortcuts dir v best=0
  for dir in /usr/share/cosmic/"$base"/v* "${XDG_CONFIG_HOME:-$HOME/.config}"/cosmic/"$base"/v*; do
    v=${dir##*/v}
    [[ -d $dir && $v =~ ^[0-9]+$ ]] && ((v > best)) && best=$v
  done
  echo "v$((best > 0 ? best : 1))"
}

case ${1:-} in
  cosmic-version) cosmic_version ;;
  list) printf '%s\n' "$KEYS" ;;
  hyprland) [[ $# -ge 2 ]] || die "hyprland TACK [lua|conf]"; hyprland "$2" "${3:-lua}" ;;
  cosmic-add) [[ $# -eq 3 ]] || die "cosmic-add FILE TACK"; cosmic_add "$2" "$3" ;;
  cosmic-remove) [[ $# -eq 2 ]] || die "cosmic-remove FILE"; cosmic_remove "$2" ;;
  *) sed -n '2,/^$/p' "$0" | sed -e 's/^# \{0,1\}//'; exit 2 ;;
esac

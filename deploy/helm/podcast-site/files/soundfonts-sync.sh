#!/bin/sh
# Brings the SoundFont folder in line with the list (Job of the chart, values soundfonts):
# a listed file with the right sha256 stays, a missing or different one is downloaded
# (to a hidden .part file, renamed only once its sum is right), a .sf2 no longer listed
# is removed. The sum is what makes a file trusted, whatever the transport.
# Usage: soundfonts-sync.sh <list> <folder>; list lines: <file> <sha256> <https URL>.
set -eu
list=$1
dir=$2
cd "$dir"
keep=" "
failed=0
while read -r file sum url; do
	[ -n "$file" ] || continue
	# the chart checks these too; checked again, as the script deletes and renames files
	if ! printf '%s\n' "$file" | grep -Eq '^[A-Za-z0-9_-][A-Za-z0-9._-]*\.sf2$' ||
		! printf '%s\n' "$sum" | grep -Eq '^[0-9a-f]{64}$' ||
		! printf '%s\n' "$url" | grep -Eq '^https://[^[:space:]]+$'; then
		echo "некорректная строка списка: $file $sum $url" >&2
		failed=1
		continue
	fi
	keep="$keep$file "
	if [ -f "$file" ] && echo "$sum  $file" | sha256sum -c -s 2>/dev/null; then
		echo "$file: на месте, сумма совпадает"
		continue
	fi
	part=".$file.part"
	rm -f "$part"
	echo "$file: загрузка $url"
	if wget -q -T 60 -O "$part" "$url" && echo "$sum  $part" | sha256sum -c -s 2>/dev/null; then
		mv -f "$part" "$file"
		echo "$file: загружен, сумма совпадает"
	else
		rm -f "$part"
		echo "$file: не удалось загрузить или сумма не совпала" >&2
		failed=1
	fi
done <"$list"
for f in *.sf2 .*.part; do
	[ -e "$f" ] || continue
	case "$keep" in
	*" $f "*) ;;
	*)
		rm -f "$f"
		echo "$f: удалён (нет в списке)"
		;;
	esac
done
exit "$failed"

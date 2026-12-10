#!/bin/sh
# Brings the MilkDrop folder in line with the list (Job of the chart, values milkdrop): each
# archive is unpacked into a folder of its name (original, cream, textures). A folder whose
# .sha256 is the listed sum stays; otherwise the archive is downloaded (to a hidden .part
# file), checked, unpacked into a hidden folder and only then put in place of the old one.
# A folder no longer listed is removed. The sum is what makes an archive trusted, whatever
# the transport.
# Usage: milkdrop-sync.sh <list> <folder>; list lines: <name> <sha256> <https URL>.
set -eu
list=$1
dir=$2
cd "$dir"
keep=" "
failed=0
while read -r name sum url; do
	[ -n "$name" ] || continue
	# the chart checks these too; checked again, as the script deletes and renames folders
	if ! printf '%s\n' "$name" | grep -Eq '^(original|cream|textures)$' ||
		! printf '%s\n' "$sum" | grep -Eq '^[0-9a-f]{64}$' ||
		! printf '%s\n' "$url" | grep -Eq '^https://[^[:space:]]+$'; then
		echo "некорректная строка списка: $name $sum $url" >&2
		failed=1
		continue
	fi
	keep="$keep$name "
	if [ -f "$name/.sha256" ] && [ "$(cat "$name/.sha256")" = "$sum" ]; then
		echo "$name: на месте, сумма совпадает"
		continue
	fi
	part=".$name.tar.gz.part"
	new=".$name.new"
	rm -rf "$part" "$new"
	echo "$name: загрузка $url"
	if wget -q -T 60 -O "$part" "$url" && echo "$sum  $part" | sha256sum -c -s 2>/dev/null &&
		mkdir "$new" && tar -xzf "$part" -C "$new"; then
		printf '%s\n' "$sum" >"$new/.sha256"
		rm -rf ".$name.old"
		[ ! -e "$name" ] || mv "$name" ".$name.old"
		mv "$new" "$name"
		rm -rf ".$name.old" "$part"
		echo "$name: распакован, сумма совпадает"
	else
		rm -rf "$part" "$new"
		echo "$name: не удалось загрузить, сумма не совпала или архив не распаковался" >&2
		failed=1
	fi
done <"$list"
for f in * .*.part .*.new .*.old; do
	[ -e "$f" ] || continue
	# the file system's own folder (ext4)
	[ "$f" != lost+found ] || continue
	case "$keep" in
	*" $f "*) ;;
	*)
		rm -rf "$f"
		echo "$f: удалён (нет в списке)"
		;;
	esac
done
exit "$failed"

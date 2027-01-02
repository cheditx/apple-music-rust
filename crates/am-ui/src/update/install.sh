# Arguments are paths, never interpolated into shell source.
parent=$1
app=$2
stage=$3
new="$stage/Apple Music Rust.app"
old="$stage/previous.app"
program="$app/Contents/MacOS/apple-music-rust"
while kill -0 "$parent" 2>/dev/null; do /bin/sleep 0.2; done

# Keep the backup if a restore fails.
if [ -x "$new/Contents/MacOS/apple-music-rust" ] && /bin/mv "$app" "$old"; then
    if /bin/mv "$new" "$app"; then
        "$program" &
        child=$!
        /bin/sleep 4
        if kill -0 "$child" 2>/dev/null; then
            /bin/rm -rf "$stage"
            exit 0
        fi
        /bin/mv "$app" "$new" || exit 1
    fi
    /bin/mv "$old" "$app" || exit 1
fi
/bin/rm -rf "$stage"
exec "$program"

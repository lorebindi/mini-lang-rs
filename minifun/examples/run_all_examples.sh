#!/usr/bin/env bash
# Runs all .fun examples in this directory and compares their output
# against the expected values specified in the comments at the beginning
# of each file:
#
#   // Typechecker: Hindley-Milner (hm)
#   // Expected type: Int
#   // Expected result: 42
#
# Usage: bash run_examples.bash (from any directory)

set -u

EXAMPLES_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MANIFEST="$EXAMPLES_DIR/../Cargo.toml"

# Extracts the value of a "// <key>: <value>" comment,
# removing trailing whitespace and carriage returns.
header() {
    sed -n "s|^//[[:space:]]*$1:[[:space:]]*||p" "$2" | head -n 1 | sed 's/[[:space:]]*$//'
}

# Build once; if compilation fails, there is no point in continuing.
cargo build --quiet --manifest-path "$MANIFEST" || exit 1

passed=0
failed=0

fail() {
    echo "FAIL  $1"
    shift
    printf '      %s\n' "$@"
    failed=$((failed + 1))
}

for file in "$EXAMPLES_DIR"/*.fun; do
    [ -e "$file" ] || continue
    name="$(basename "$file")"

    expected_type="$(header 'Expected type' "$file")"
    expected_value="$(header 'Expected result' "$file")"
    if [ -z "$expected_type" ] || [ -z "$expected_value" ]; then
        fail "$name" "missing 'Expected type' or 'Expected result'"
        continue
    fi

    # Determine which typecheckers to use based on the file comments.
    # Defaults to hm if no typechecker is explicitly specified.
    declared="$(header 'Typechecker' "$file")"
    checkers=""
    echo "$declared" | grep -qiw 'basic' && checkers="basic"
    echo "$declared" | grep -qiwE 'hm|hindley' && checkers="$checkers hm"
    [ -n "$checkers" ] || checkers="hm"

    for checker in $checkers; do
        label="$name [$checker]"
        output="$(cargo run --quiet --manifest-path "$MANIFEST" -- "$file" --typechecker "$checker" 2>&1)"
        status=$?

        if [ "$status" -ne 0 ]; then
            fail "$label" "exited with status code $status:" "$output"
            continue
        fi

        actual_type="$(printf '%s\n' "$output" | sed -n 's/^type: //p')"
        actual_value="$(printf '%s\n' "$output" | sed -n 's/^value: //p')"

        if [ "$actual_type" = "$expected_type" ] && [ "$actual_value" = "$expected_value" ]; then
            echo "OK    $label"
            passed=$((passed + 1))
        else
            fail "$label" \
                "type:      expected '$expected_type', got '$actual_type'" \
                "result:    expected '$expected_value', got '$actual_value'"
        fi
    done
done

echo
echo "Passed: $passed   Failed: $failed"

# Return a non-zero exit code if any test failed or no tests were executed.
[ "$failed" -eq 0 ] && [ "$passed" -gt 0 ]
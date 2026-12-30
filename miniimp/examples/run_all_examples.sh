#!/usr/bin/env bash
# Runs MiniImp examples in both interpreted and compiled modes and checks the results.
# Usage: ./examples/test.sh                 (maximal blocks)
#        BLOCKS=minimal ./examples/test.sh  (minimal blocks)

set -u

# The script is located in examples/: move to the crate root, one directory up.
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1

FACTORIAL="examples/fact.imp"
SUM="examples/sum.imp"
PRIMES="examples/sum_first_n_prime_number.imp"
FIBONACCI="examples/fibonacci.imp"
OPTIMIZATIONS="examples/optimizations.imp"
UNDEFINED="examples/undefined.imp"

BLOCKS="${BLOCKS:-maximal}"
MINIIMP="../target/release/miniimp"

passed=0
failed=0

check() { # label, expected, actual
    if [[ "$3" == "$2" ]]; then
        printf '  OK    %-24s -> %s\n' "$1" "$3"
        passed=$((passed + 1))
    else
        printf '  FAIL  %-24s expected %s, got %s\n' "$1" "$2" "${3:-<nothing>}"
        failed=$((failed + 1))
    fi
}

# Extract the last integer from the output (ignoring any labels).
last_int() {
    grep -oE -- '-?[0-9]+' <<< "$1" | tail -n 1
}

test_program() { # file, followed by input:expected pairs
    local file=$1
    shift
    local name binary out pair input expected
    name=$(basename "$file")
    binary="build/${name%.*}.out"

    echo
    echo "== $file"

    if [[ ! -f "$file" ]]; then
        echo "  FAIL  file not found"
        failed=$((failed + 1))
        return
    fi

    echo " interpreted:"
    for pair in "$@"; do
        input=${pair%%:*}
        expected=${pair#*:}
        if out=$("$MINIIMP" run "$file" "$input" --blocks "$BLOCKS"); then
            check "n=$input" "$expected" "$out"
        else
            check "n=$input" "$expected" "execution error"
        fi
    done

    echo " compiled:"
    # Remove the previous binary to avoid testing an outdated compilation.
    rm -f "$binary"
    if ! "$MINIIMP" compile "$file" --blocks "$BLOCKS" || [[ ! -x "$binary" ]]; then
        echo "  FAIL  compilation failed"
        failed=$((failed + 1))
        return
    fi

    for pair in "$@"; do
        input=${pair%%:*}
        expected=${pair#*:}
        # Pass the input both as a command-line argument and through stdin,
        # so the script works with either version of wrapper.c.
        if out=$("./$binary" "$input" <<< "$input"); then
            check "n=$input" "$expected" "$(last_int "$out")"
        else
            check "n=$input" "$expected" "execution error"
        fi
    done
}

# The compiler must reject the program because of an undefined variable.
test_undefined() { # file, name of the undefined variable
    local file=$1 variable=$2 out

    echo
    echo "== $file (compilation must fail)"

    if [[ ! -f "$file" ]]; then
        echo "  FAIL  file not found"
        failed=$((failed + 1))
        return
    fi

    if out=$("$MINIIMP" compile "$file" --blocks "$BLOCKS" 2>&1); then
        check "compile" "rejected" "accepted"
    elif [[ $out == *"use of possibly undefined variables: $variable"* ]]; then
        check "compile" "rejected" "rejected"
    else
        check "compile" "rejected" "another error: $out"
    fi
}

cargo build --release || exit 1

# Factorial (returns 0 for negative inputs).
test_program "$FACTORIAL" -3:0 0:1 5:120 10:3628800 20:2432902008176640000

# Sum of the first n natural numbers.
test_program "$SUM" 0:0 1:1 5:15 100:5050 1000:500500

# Sum of the first n prime numbers.
test_program "$PRIMES" 0:0 1:2 5:28 10:129 100:24133

# n-th Fibonacci number.
test_program "$FIBONACCI" 0:0 1:1 10:55 50:12586269025 90:2880067194370816120

# Code that the optimizations can simplify.
test_program "$OPTIMIZATIONS" -1:2 0:2 1:10 5:42 10:82

# x is defined in only one branch.
test_undefined "$UNDEFINED" x

echo
echo "Passed: $passed, failed: $failed"
((failed == 0))

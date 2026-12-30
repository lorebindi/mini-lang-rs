// Typechecker: Basic
// Expected type: Int
// Expected result: 120

letfun factorial n: Int -> Int =
    if n < 1 then
        1
    else
        n * factorial (n - 1)
in
let apply = fun f: Int -> Int =>
    fun x: Int =>
        f x
in
apply factorial 5
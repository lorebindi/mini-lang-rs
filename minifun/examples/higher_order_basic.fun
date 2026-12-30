// Typechecker: Basic
// Expected type: Int
// Expected result: 36

let compose = fun f: Int -> Int => fun g: Int -> Int => fun x: Int => f (g x) in
let increment = fun n: Int => n + 1 in
let square = fun n: Int => n * n in
let transform = compose square increment in
transform 5
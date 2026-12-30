// Typechecker: Hindley-Milner (hm)
// Expected type: Int
// Expected result: 100

let compose = fun f => fun g => fun x => f (g x) in
let twice = fun f => fun x => f (f x) in
let increment = fun n => n + 1 in
let square = fun n => n * n in
let transform = compose square increment in
twice transform 2
// Typechecker: Hindley-Milner (hm)
// Expected type: Int
// Expected result: 42

let id = fun x => x in
let apply = fun f => fun x => f x in
let increment = fun n => n + 1 in
let result = apply increment 41 in
id result
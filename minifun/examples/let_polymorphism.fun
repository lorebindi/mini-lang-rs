// Typechecker: Hindley-Milner (hm)
// Expected type: Int
// Expected result: 42

let identity = fun x => x in
let apply = fun f => fun x => f x in
let integer_value = apply identity 42 in
let boolean_value = apply identity true in
if boolean_value then
    integer_value
else
    0
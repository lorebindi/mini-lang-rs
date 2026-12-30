// Typechecker: Hindley-Milner (hm)
// Expected type: Int
// Expected result: 42

letfun iterate n =
    fun f =>
        fun x =>
            if n < 1 then
                x
            else
                iterate (n - 1) f (f x)
in
let increment = fun x => x + 1 in
iterate 5 increment 37
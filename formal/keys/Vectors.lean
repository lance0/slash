import Keys.Spec

/-!
Writes pseudo-random cases with the answers of `Keys.Spec`, for the replay in
`crates/slash-hash/tests/model.rs`. One case per line, addresses in hex:

    <addr|prefix|path> <v4|v6> <address> <length> <path ID> invalid
    <addr|prefix|path> <v4|v6> <address> <length> <path ID> <network> <strict> <write>...

Usage: `vectors <seed> <cases> [host | length | id | family | low]`. The last
argument breaks the spec in one place, and the replay must then disagree.
-/

open Keys

abbrev Gen := StateM StdGen

def below (n : Nat) : Gen Nat := modifyGet fun g => randNat g 0 (n - 1)

def hex (n : Nat) : String := String.ofList (Nat.toDigits 16 n)

def bswap64 (x : Nat) : Nat :=
  let b i := (x / 256 ^ i) % 256
  b 0 * 256 ^ 7 + b 1 * 256 ^ 6 + b 2 * 256 ^ 5 + b 3 * 256 ^ 4 +
    b 4 * 256 ^ 3 + b 5 * 256 ^ 2 + b 6 * 256 + b 7

def Keys.Write.show : Write → String
  | .u64 v => s!"u64:{hex v}"
  | .u32 v => s!"u32:{hex v}"
  | .bytes v => s!"bytes:{hex v}"
  | .short addr first => s!"bytes:{hex (addr * 2 ^ 64 + bswap64 first)}"
  | .long first addr => s!"long:{hex (bswap64 first * 2 ^ 128 + addr)}"

/-- Random addresses, and the edges that random ones never hit. -/
def genAddr (width : Nat) : Gen Nat := do
  let r ← below (2 ^ width)
  match ← below 6 with
  | 0 => return 0
  | 1 => return 2 ^ width - 1
  | 2 => return 2 ^ (← below width)
  | 3 => return r / 2 ^ (width / 2) * 2 ^ (width / 2)
  | _ => return r

def genId : Gen Nat := do
  match ← below 4 with
  | 0 => return 0
  | 1 => return 2 ^ 32 - 1
  | _ => below (2 ^ 32)

/-- The writes of a key, or of a broken spec. -/
def answer (broken : String) (k : Key) : List Write :=
  let k : Key := match broken, k with
    | "length", .pfx f p => .pfx f { p with len := 0 }
    | "length", .path f p id => .path f { p with len := 0 } id
    | "id", .path f p _ => .path f p 0
    | "low", .addr .v6 a => .addr .v6 (a / 2 ^ 64 * 2 ^ 64)
    | "low", .pfx .v6 p => .pfx .v6 { p with addr := p.addr / 2 ^ 64 * 2 ^ 64 }
    | "low", .path .v6 p id => .path .v6 { p with addr := p.addr / 2 ^ 64 * 2 ^ 64 } id
    | _, k => k
  let tag := if broken = "family" then (k.tag + 1) / 2 else k.tag
  k.writesWith tag

def genCase (broken : String) : Gen String := do
  let f := if (← below 2) = 0 then Family.v4 else .v6
  let addr ← genAddr f.width
  let len ← below (f.width + 3)
  let id ← genId
  let kind := #["addr", "prefix", "path"][← below 3]!
  let family := if f = .v4 then "v4" else "v6"
  let input := s!"{kind} {family} {hex addr} {len} {id}"
  let line (network : Nat) (strict : Bool) (k : Key) : String :=
    " ".intercalate <| [input, hex network, if strict then "1" else "0"]
      ++ (answer broken k).map Write.show
  if kind = "addr" then return line addr true (.addr f addr)
  let some p := Prefix.new f addr len | return s!"{input} invalid"
  let p := if broken = "host" then { p with addr } else p
  let key := if kind = "prefix" then Key.pfx f p else .path f p id
  return line p.addr (Prefix.strict f addr len).isSome key

def main (args : List String) : IO UInt32 := do
  let some seed := (args[0]?).bind String.toNat? | return 2
  let some cases := (args[1]?).bind String.toNat? | return 2
  let broken := args[2]?.getD ""
  unless ["", "host", "length", "id", "family", "low"].contains broken do return 2
  let out ← IO.getStdout
  let mut g := mkStdGen seed
  for _ in [0:cases] do
    let (line, next) := (genCase broken).run g
    g := next
    out.putStrLn line
  return 0

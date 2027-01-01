/-!
The v0.1 keys and what each feeds a hasher, from sections 2 to 4 of
`docs/contract.md`. Addresses are numbers: the first octet is the highest.
-/

namespace Keys

/-- One call on the hasher. -/
inductive Write where
  | u64 (value : Nat)
  | u32 (value : Nat)
  /-- Sixteen bytes, as the big-endian number they spell. -/
  | bytes (value : Nat)
  /-- A short IPv6 block: the top 64 address bits, then a word little-endian. -/
  | short (addr first : Nat)
  deriving DecidableEq, Repr

inductive Family where
  | v4
  | v6
  deriving DecidableEq, Repr

def Family.width : Family → Nat
  | .v4 => 32
  | .v6 => 128

/-- Clear the host bits. -/
def network (width addr len : Nat) : Nat :=
  addr / 2 ^ (width - len) * 2 ^ (width - len)

structure Prefix where
  addr : Nat
  len : Nat
  deriving DecidableEq, Repr

/-- `new`: host bits are cleared, and a length past the width is an error. -/
def Prefix.new (f : Family) (addr len : Nat) : Option Prefix :=
  if len ≤ f.width then some ⟨network f.width addr len, len⟩ else none

/-- `strict`: host bits are an error too. -/
def Prefix.strict (f : Family) (addr len : Nat) : Option Prefix :=
  if len ≤ f.width ∧ network f.width addr len = addr then some ⟨addr, len⟩ else none

/-- What the private fields of a Rust prefix guarantee. -/
def Prefix.Valid (f : Family) (p : Prefix) : Prop :=
  p.addr < 2 ^ f.width ∧ p.len ≤ f.width ∧ network f.width p.addr p.len = p.addr

inductive Key where
  | addr (f : Family) (addr : Nat)
  | pfx (f : Family) (p : Prefix)
  | path (f : Family) (p : Prefix) (id : Nat)
  deriving DecidableEq, Repr

def Key.Valid : Key → Prop
  | .addr f a => a < 2 ^ f.width
  | .pfx f p => p.Valid f
  | .path f p id => p.Valid f ∧ id < 2 ^ 32

def Key.tag : Key → Nat
  | .addr .v4 _ => 1
  | .addr .v6 _ => 2
  | .pfx .v4 _ => 3
  | .pfx .v6 _ => 4
  | .path .v4 _ _ => 5
  | .path .v6 _ _ => 6

/-- The first word below its tag. -/
def Key.payload : Key → Nat
  | .addr .v4 a => a
  | .addr .v6 _ => 0
  | .pfx .v4 p | .path .v4 p _ => p.addr * 256 + p.len
  | .pfx .v6 p => p.len
  | .path .v6 p id => id * 256 + p.len

/-- How an IPv6 address reaches the hasher. The proofs need only these two
properties, so changing the encoding does not touch them. -/
structure Mix where
  writes : Nat → List Write
  length_eq : ∀ a b, (writes a).length = (writes b).length
  injective : ∀ a b, a < 2 ^ 128 → b < 2 ^ 128 → writes a = writes b → a = b

/-- What follows the first word. -/
def Key.rest (m : Mix) : Key → List Write
  | .addr .v4 _ | .pfx .v4 _ => []
  | .path .v4 _ id => [.u32 id]
  | .addr .v6 a => m.writes a
  | .pfx .v6 p | .path .v6 p _ => m.writes p.addr

def head (tag payload : Nat) : Write := .u64 (tag * 2 ^ 56 + payload)

/-- A short IPv6 prefix or path: the top 64 address bits, then the first word. -/
def shortBlock (tag payload addr : Nat) : Write :=
  .short (addr / 2 ^ 64) (tag * 2 ^ 56 + payload)

/-- Whether a key writes one short IPv6 block. -/
def Key.isShort : Key → Bool
  | .pfx .v6 p => p.len ≤ 64
  | .path .v6 p _ => p.len ≤ 64
  | _ => false

/-- The writes of a key, with the tag exposed for the broken-family replay. -/
def Key.writesWith (m : Mix) (tag : Nat) : Key → List Write
  | .pfx .v6 p =>
      if p.len ≤ 64 then [shortBlock tag p.len p.addr]
      else head tag p.len :: m.writes p.addr
  | .path .v6 p id =>
      let payload := id * 256 + p.len
      if p.len ≤ 64 then [shortBlock tag payload p.addr]
      else head tag payload :: m.writes p.addr
  | k => head tag k.payload :: k.rest m

def Key.writes (m : Mix) (k : Key) : List Write :=
  k.writesWith m k.tag

/-- The address as one 16-byte write. -/
def Mix.whole : Mix where
  writes a := [.bytes a]
  length_eq _ _ := rfl
  injective _ _ _ _ h := by simpa using h

def fold (w : Nat) : Nat := w ^^^ (w >>> 32)

theorem fold_fold {w : Nat} (h : w < 2 ^ 64) : fold (fold w) = w := by
  apply Nat.eq_of_testBit_eq
  intro i
  have high : w.testBit (32 + (32 + i)) = false :=
    Nat.testBit_lt_two_pow (Nat.lt_of_lt_of_le h (Nat.pow_le_pow_right (by decide) (by omega)))
  simp only [fold, Nat.testBit_xor, Nat.testBit_shiftRight, high]
  cases w.testBit i <;> cases w.testBit (32 + i) <;> rfl

/-- The address as two folded halves. -/
def Mix.halves : Mix where
  writes a := [.u64 (fold (a / 2 ^ 64)), .u64 (fold (a % 2 ^ 64))]
  length_eq _ _ := rfl
  injective a b ha hb h := by
    simp only [List.cons.injEq, Write.u64.injEq, and_true] at h
    have hi := congrArg fold h.1
    have lo := congrArg fold h.2
    rw [fold_fold (by omega), fold_fold (by omega)] at hi lo
    omega

end Keys

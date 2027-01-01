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
  /-- A long IPv6 block: the first word little-endian, then the 16 address octets. -/
  | long (first addr : Nat)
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

/-- The first word as a write. -/
def head (tag payload : Nat) : Write := .u64 (tag * 2 ^ 56 + payload)

/-- A short IPv6 prefix or path: the top 64 address bits, then the first word little-endian. -/
def shortBlock (tag payload addr : Nat) : Write :=
  .short (addr / 2 ^ 64) (tag * 2 ^ 56 + payload)

/-- A long IPv6 key: the first word little-endian, then the 16 address octets. -/
def longBlock (tag payload addr : Nat) : Write :=
  .long (tag * 2 ^ 56 + payload) addr

/-- What follows the first word of a v4 key. -/
def Key.rest : Key → List Write
  | .path .v4 _ id => [.u32 id]
  | _ => []

/-- Whether a key writes one short IPv6 block. -/
def Key.isShort : Key → Bool
  | .pfx .v6 p => p.len ≤ 64
  | .path .v6 p _ => p.len ≤ 64
  | _ => false

/-- Whether a key is an IPv4 path, the only key that writes two items. -/
def Key.isV4Path : Key → Bool
  | .path .v4 _ _ => true
  | _ => false

/-- Whether a key belongs to the IPv6 family. -/
def Key.isV6 : Key → Bool
  | .addr .v6 _ | .pfx .v6 _ | .path .v6 _ _ => true
  | _ => false

/-- Whether a key writes one long IPv6 block. -/
def Key.isLong : Key → Bool
  | .addr .v6 _ => true
  | .pfx .v6 p => decide (64 < p.len)
  | .path .v6 p _ => decide (64 < p.len)
  | _ => false

/-- The writes of a key, with the tag exposed for the broken-family replay. -/
def Key.writesWith (tag : Nat) : Key → List Write
  | .pfx .v6 p =>
      if p.len ≤ 64 then [shortBlock tag p.len p.addr]
      else [longBlock tag p.len p.addr]
  | .path .v6 p id =>
      let payload := id * 256 + p.len
      if p.len ≤ 64 then [shortBlock tag payload p.addr]
      else [longBlock tag payload p.addr]
  | .addr .v6 a => [longBlock tag 0 a]
  | k => head tag k.payload :: k.rest

def Key.writes (k : Key) : List Write :=
  k.writesWith k.tag

end Keys

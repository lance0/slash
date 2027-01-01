import Keys.Spec

/-! What the contract promises about identity, for every key. -/

namespace Keys

/-! ## One network, one key -/

theorem network_le (width addr len : Nat) : network width addr len ≤ addr :=
  Nat.div_mul_le_self ..

/-- `new` only ever moves an address to the start of its own network. -/
theorem lt_network_add (width addr len : Nat) :
    addr < network width addr len + 2 ^ (width - len) := by
  have := Nat.div_add_mod addr (2 ^ (width - len))
  have := Nat.mod_lt addr (Nat.two_pow_pos (width - len))
  rw [network, Nat.mul_comm]
  omega

theorem network_network (width addr len : Nat) :
    network width (network width addr len) len = network width addr len := by
  simp only [network]
  rw [Nat.mul_div_cancel _ (Nat.two_pow_pos _)]

theorem new_valid {f : Family} {addr len : Nat} {p : Prefix} (ha : addr < 2 ^ f.width)
    (h : Prefix.new f addr len = some p) : p.Valid f := by
  simp only [Prefix.new, Option.ite_none_right_eq_some, Option.some.injEq] at h
  obtain ⟨hl, rfl⟩ := h
  exact ⟨Nat.lt_of_le_of_lt (network_le ..) ha, hl, network_network ..⟩

/-- Two addresses give the same key exactly when they share the network bits. -/
theorem new_eq_iff {f : Family} {a b len : Nat} (hl : len ≤ f.width) :
    Prefix.new f a len = Prefix.new f b len ↔
      a / 2 ^ (f.width - len) = b / 2 ^ (f.width - len) := by
  simp only [Prefix.new, hl, ite_true, Option.some.injEq, Prefix.mk.injEq, and_true, network]
  exact ⟨Nat.eq_of_mul_eq_mul_right (Nat.two_pow_pos _), fun h => by rw [h]⟩

/-- Rebuilding a key from its own parts changes nothing, with either constructor. -/
theorem rebuild {f : Family} {p : Prefix} (h : p.Valid f) :
    Prefix.new f p.addr p.len = some p ∧ Prefix.strict f p.addr p.len = some p := by
  obtain ⟨_, hl, hn⟩ := h
  simp [Prefix.new, Prefix.strict, hl, hn]

/-- `strict` accepts exactly the input that `new` leaves alone. -/
theorem strict_eq_some_iff {f : Family} {addr len : Nat} {p : Prefix} :
    Prefix.strict f addr len = some p ↔ Prefix.new f addr len = some p ∧ p.addr = addr := by
  simp only [Prefix.strict, Prefix.new, Option.ite_none_right_eq_some, Option.some.injEq]
  constructor
  · rintro ⟨⟨hl, hn⟩, rfl⟩
    exact ⟨⟨hl, by rw [hn]⟩, rfl⟩
  · rintro ⟨⟨hl, rfl⟩, hn⟩
    exact ⟨⟨hl, hn⟩, by simp only [Prefix.mk.injEq, and_true]; exact hn.symm⟩

/-! ## Different keys, different writes -/

theorem payload_lt {k : Key} (h : k.Valid) : k.payload < 2 ^ 56 := by
  rcases k with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    simp only [Key.Valid, Prefix.Valid, Family.width, Key.payload] at * <;> omega

theorem head_inj {t u p q : Nat} (hp : p < 2 ^ 56) (hq : q < 2 ^ 56) (h : head t p = head u q) :
    t = u ∧ p = q := by
  simp only [head, Write.u64.injEq] at h
  omega

theorem tag_lt {k : Key} : k.tag < 2 ^ 8 := by
  rcases k with ⟨_ | _, _⟩ | ⟨_ | _, _⟩ | ⟨_ | _, _, _⟩ <;> simp [Key.tag]

theorem low_zero {p : Prefix} (hv : p.Valid .v6) (hl : p.len ≤ 64) :
    p.addr / 2 ^ 64 * 2 ^ 64 = p.addr := by
  simp only [Prefix.Valid, Family.width] at hv
  rcases hv with ⟨hlt, hle, hn⟩
  simp only [network] at hn
  have h64 : 2 ^ (128 - p.len) = 2 ^ 64 * 2 ^ (128 - p.len - 64) := by
    rw [← Nat.pow_add]
    congr 1
    omega
  rw [h64] at hn
  let c := 2 ^ (128 - p.len - 64)
  let q := p.addr / (2 ^ 64 * c)
  have hdvd : 2 ^ 64 ∣ p.addr := by
    refine ⟨q * c, ?_⟩
    calc
      p.addr = q * (2 ^ 64 * c) := hn.symm
      _ = 2 ^ 64 * (q * c) := by ac_rfl
  exact Nat.div_mul_cancel hdvd

theorem shortBlock_inj {t u p q a b : Nat}
    (hp : p < 2 ^ 56) (hq : q < 2 ^ 56)
    (h : shortBlock t p a = shortBlock u q b) :
    t = u ∧ p = q ∧ a / 2 ^ 64 = b / 2 ^ 64 := by
  simp only [shortBlock, Write.short.injEq] at h
  have hh : head t p = head u q := by
    simp only [head, Write.u64.injEq]
    exact h.2
  obtain ⟨ht, hp'⟩ := head_inj hp hq hh
  exact ⟨ht, hp', h.1⟩

theorem longBlock_inj {t u p q a b : Nat}
    (hp : p < 2 ^ 56) (hq : q < 2 ^ 56)
    (h : longBlock t p a = longBlock u q b) :
    t = u ∧ p = q ∧ a = b := by
  simp only [longBlock, Write.long.injEq] at h
  have hh : head t p = head u q := by
    simp only [head, Write.u64.injEq]
    exact h.1
  obtain ⟨ht, hp'⟩ := head_inj hp hq hh
  exact ⟨ht, hp', h.2⟩

theorem writesWith_short_length {tag : Nat} {k : Key} (h : k.isShort = true) :
    (k.writesWith tag).length = 1 := by
  rcases k with ⟨_ | _, _⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    simp [Key.isShort] at h
  all_goals simp [Key.writesWith, h]

theorem short_writes_equal {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (hjs : j.isShort = true) (hks : k.isShort = true)
    (h : j.writesWith j.tag = k.writesWith k.tag) : j = k := by
  rcases j with ⟨_ | _, _⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    rcases k with ⟨_ | _, _⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
    simp [Key.isShort] at hjs hks
  all_goals simp_all [Key.writesWith]
  · obtain ⟨_, hpay, hhi⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
    simp only [Key.payload] at hpay
    have hp := low_zero hj hjs
    have hq := low_zero hk hks
    have ha : p.addr = q.addr := by omega
    have hlen : p.len = q.len := hpay
    cases p; cases q; simp_all
  · obtain ⟨htag, _, _⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
    simp [Key.tag] at htag
  · obtain ⟨htag, _, _⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
    simp [Key.tag] at htag
  · obtain ⟨_, hpay, hhi⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
    simp only [Key.payload] at hpay
    have hlen : p.len ≤ 64 := hjs
    have hlen' : q.len ≤ 64 := hks
    have hid : id < 2 ^ 32 := hj.2
    have hid' : id' < 2 ^ 32 := hk.2
    have hpay' : id = id' ∧ p.len = q.len := by omega
    have hp := low_zero hj.1 hlen
    have hq := low_zero hk.1 hlen'
    have ha : p.addr = q.addr := by omega
    cases p; cases q; simp_all

theorem long_writes_equal {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (hjs : j.isLong = true) (hks : k.isLong = true)
    (h : j.writesWith j.tag = k.writesWith k.tag) : j = k := by
  rcases j with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    rcases k with ⟨_ | _, b⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
    simp [Key.isLong] at hjs hks
  · -- addr v6 / addr v6
    simp [Key.writesWith] at h
    obtain ⟨_, _, haddr⟩ := longBlock_inj (payload_lt hj) (payload_lt hk) h
    exact congrArg (Key.addr .v6) haddr
  · -- addr v6 / pfx v6
    have hq : ¬ q.len ≤ 64 := by omega
    simp [Key.writesWith, hq] at h
    have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- addr v6 / path v6
    have hq : ¬ q.len ≤ 64 := by omega
    simp [Key.writesWith, hq] at h
    have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- pfx v6 / addr v6
    have hp : ¬ p.len ≤ 64 := by omega
    simp [Key.writesWith, hp] at h
    have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- pfx v6 / pfx v6
    have hp : ¬ p.len ≤ 64 := by omega
    have hq : ¬ q.len ≤ 64 := by omega
    simp [Key.writesWith, hp, hq] at h
    obtain ⟨_, hpay, haddr⟩ := longBlock_inj (payload_lt hj) (payload_lt hk) h
    simp only [Key.payload] at hpay
    cases p; cases q; simp_all
  · -- pfx v6 / path v6
    have hp : ¬ p.len ≤ 64 := by omega
    have hq : ¬ q.len ≤ 64 := by omega
    simp [Key.writesWith, hp, hq] at h
    have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- path v6 / addr v6
    have hp : ¬ p.len ≤ 64 := by omega
    simp [Key.writesWith, hp] at h
    have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- path v6 / pfx v6
    have hp : ¬ p.len ≤ 64 := by omega
    have hq : ¬ q.len ≤ 64 := by omega
    simp [Key.writesWith, hp, hq] at h
    have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- path v6 / path v6
    have hp : ¬ p.len ≤ 64 := by omega
    have hq : ¬ q.len ≤ 64 := by omega
    simp [Key.writesWith, hp, hq] at h
    obtain ⟨_, hpay, haddr⟩ := longBlock_inj (payload_lt hj) (payload_lt hk) h
    simp only [Key.payload] at hpay
    simp only [Key.Valid, Prefix.Valid, Family.width] at hj hk
    have hid : id = id' ∧ p.len = q.len := by omega
    cases p; cases q; simp_all

theorem writesWith_length {tag : Nat} (k : Key) :
    (k.writesWith tag).length = if k.isV4Path then 2 else 1 := by
  rcases k with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩
  · simp [Key.writesWith, Key.isV4Path, Key.rest]
  · simp [Key.writesWith, Key.isV4Path]
  · simp [Key.writesWith, Key.isV4Path, Key.rest]
  · by_cases hp : p.len ≤ 64 <;> simp [Key.writesWith, Key.isV4Path, hp]
  · simp [Key.writesWith, Key.isV4Path, Key.rest]
  · by_cases hp : p.len ≤ 64 <;> simp [Key.writesWith, Key.isV4Path, hp]

theorem v4_pair_equal {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (hjs : j.isV4Path = false) (hks : k.isV4Path = false)
    (hjv : j.isV6 = false) (hkv : k.isV6 = false)
    (h : j.writesWith j.tag = k.writesWith k.tag) : j = k := by
  rcases j with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    rcases k with ⟨_ | _, b⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
    simp [Key.isV6, Key.isV4Path] at hjv hkv hjs hks
  · -- addr v4 / addr v4
    simp only [Key.writesWith, Key.rest, List.cons.injEq, and_true] at h
    have hpay := (head_inj (payload_lt hj) (payload_lt hk) h).2
    simp only [Key.payload] at hpay
    exact congrArg (Key.addr .v4) hpay
  · -- addr v4 / pfx v4
    simp only [Key.writesWith, Key.rest, List.cons.injEq, and_true] at h
    have htag := (head_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- pfx v4 / addr v4
    simp only [Key.writesWith, Key.rest, List.cons.injEq, and_true] at h
    have htag := (head_inj (payload_lt hj) (payload_lt hk) h).1
    simp [Key.tag] at htag
  · -- pfx v4 / pfx v4
    simp only [Key.writesWith, Key.rest, List.cons.injEq, and_true] at h
    have hpay := (head_inj (payload_lt hj) (payload_lt hk) h).2
    rcases p with ⟨pa, pl⟩
    rcases q with ⟨qa, ql⟩
    simp only [Key.Valid, Prefix.Valid, Family.width, Key.payload] at hj hk hpay
    have heq : pa = qa ∧ pl = ql := by omega
    rcases heq with ⟨rfl, rfl⟩
    rfl

theorem v6_pair_equal {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (hjv : j.isV6 = true) (hkv : k.isV6 = true)
    (h : j.writesWith j.tag = k.writesWith k.tag) : j = k := by
  rcases j with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    rcases k with ⟨_ | _, b⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
    simp [Key.isV6] at hjv hkv
  · -- addr v6 / addr v6
    simp only [Key.writesWith, List.cons.injEq, and_true] at h
    obtain ⟨_, _, haddr⟩ := longBlock_inj (payload_lt hj) (payload_lt hk) h
    exact congrArg (Key.addr .v6) haddr
  · -- addr v6 / pfx v6
    by_cases hq : q.len ≤ 64
    · simp [Key.writesWith, hq, shortBlock, longBlock] at h
    · simp [Key.writesWith, hq] at h
      have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
      simp [Key.tag] at htag
  · -- addr v6 / path v6
    by_cases hq : q.len ≤ 64
    · simp [Key.writesWith, hq, shortBlock, longBlock] at h
    · simp [Key.writesWith, hq] at h
      have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
      simp [Key.tag] at htag
  · -- pfx v6 / addr v6
    by_cases hp : p.len ≤ 64
    · simp [Key.writesWith, hp, shortBlock, longBlock] at h
    · simp [Key.writesWith, hp] at h
      have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
      simp [Key.tag] at htag
  · -- pfx v6 / pfx v6
    by_cases hp : p.len ≤ 64 <;> by_cases hq : q.len ≤ 64
    · have hjS : (Key.pfx .v6 p).isShort = true := by simp [Key.isShort, hp]
      have hkS : (Key.pfx .v6 q).isShort = true := by simp [Key.isShort, hq]
      exact short_writes_equal hj hk hjS hkS h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · have hjL : (Key.pfx .v6 p).isLong = true := by
        simp [Key.isLong, show 64 < p.len by omega]
      have hkL : (Key.pfx .v6 q).isLong = true := by
        simp [Key.isLong, show 64 < q.len by omega]
      exact long_writes_equal hj hk hjL hkL h
  · -- pfx v6 / path v6
    by_cases hp : p.len ≤ 64 <;> by_cases hq : q.len ≤ 64
    · have hjS : (Key.pfx .v6 p).isShort = true := by simp [Key.isShort, hp]
      have hkS : (Key.path .v6 q id').isShort = true := by simp [Key.isShort, hq]
      exact short_writes_equal hj hk hjS hkS h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · have hjL : (Key.pfx .v6 p).isLong = true := by
        simp [Key.isLong, show 64 < p.len by omega]
      have hkL : (Key.path .v6 q id').isLong = true := by
        simp [Key.isLong, show 64 < q.len by omega]
      exact long_writes_equal hj hk hjL hkL h
  · -- path v6 / addr v6
    by_cases hp : p.len ≤ 64
    · simp [Key.writesWith, hp, shortBlock, longBlock] at h
    · simp [Key.writesWith, hp] at h
      have htag := (longBlock_inj (payload_lt hj) (payload_lt hk) h).1
      simp [Key.tag] at htag
  · -- path v6 / pfx v6
    by_cases hp : p.len ≤ 64 <;> by_cases hq : q.len ≤ 64
    · have hjS : (Key.path .v6 p id).isShort = true := by simp [Key.isShort, hp]
      have hkS : (Key.pfx .v6 q).isShort = true := by simp [Key.isShort, hq]
      exact short_writes_equal hj hk hjS hkS h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · have hjL : (Key.path .v6 p id).isLong = true := by
        simp [Key.isLong, show 64 < p.len by omega]
      have hkL : (Key.pfx .v6 q).isLong = true := by
        simp [Key.isLong, show 64 < q.len by omega]
      exact long_writes_equal hj hk hjL hkL h
  · -- path v6 / path v6
    by_cases hp : p.len ≤ 64 <;> by_cases hq : q.len ≤ 64
    · have hjS : (Key.path .v6 p id).isShort = true := by simp [Key.isShort, hp]
      have hkS : (Key.path .v6 q id').isShort = true := by simp [Key.isShort, hq]
      exact short_writes_equal hj hk hjS hkS h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · simp [Key.writesWith, hp, hq, shortBlock, longBlock] at h
    · have hjL : (Key.path .v6 p id).isLong = true := by
        simp [Key.isLong, show 64 < p.len by omega]
      have hkL : (Key.path .v6 q id').isLong = true := by
        simp [Key.isLong, show 64 < q.len by omega]
      exact long_writes_equal hj hk hjL hkL h

theorem v6_v4_never_equal {j k : Key} (hjv : j.isV6 = true) (hkv : k.isV6 = false)
    (h : j.writesWith j.tag = k.writesWith k.tag) : False := by
  rcases j with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    rcases k with ⟨_ | _, b⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
    simp [Key.isV6] at hjv hkv
  all_goals
    simp only [Key.writesWith, Key.rest, Key.payload, Key.tag] at h
    try split at h
    try split at h
    simp at h
  all_goals
    simp [head, shortBlock, longBlock] at h

theorem single_writes_equal {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (hjs : j.isV4Path = false) (hks : k.isV4Path = false)
    (h : j.writesWith j.tag = k.writesWith k.tag) : j = k := by
  cases hjv : j.isV6 <;> cases hkv : k.isV6
  · exact v4_pair_equal hj hk hjs hks hjv hkv h
  · exact (v6_v4_never_equal hkv hjv h.symm).elim
  · exact (v6_v4_never_equal hjv hkv h).elim
  · exact v6_pair_equal hj hk hjv hkv h

theorem prefix_free {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (h : j.writes <+: k.writes) : j = k := by
  rw [Key.writes, Key.writes] at h
  have hjlen := writesWith_length (tag := j.tag) j
  have hklen := writesWith_length (tag := k.tag) k
  have hle : (j.writesWith j.tag).length ≤ (k.writesWith k.tag).length := by
    rw [List.prefix_iff_eq_take] at h
    rw [h, List.length_take]
    omega
  cases hjs : j.isV4Path <;> cases hks : k.isV4Path
  · -- neither is a v4 path: both single writes
    have hj1 : (j.writesWith j.tag).length = 1 := by simpa [hjs] using hjlen
    have hk1 : (k.writesWith k.tag).length = 1 := by simpa [hks] using hklen
    have heq : j.writesWith j.tag = k.writesWith k.tag :=
      h.eq_of_length (by omega)
    exact single_writes_equal hj hk hjs hks heq
  · -- j single, k v4 path: a single write never starts a v4 path
    rcases j with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
      rcases k with ⟨_ | _, b⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
      simp [Key.isV4Path] at hjs hks
    all_goals
      simp only [Key.writesWith, Key.rest, Key.payload, Key.tag] at h
      try (split at h <;> try split at h)
    all_goals
      simp [head, shortBlock, longBlock] at h
    all_goals
      simp_all [Key.Valid, Prefix.Valid, Family.width]
    all_goals
      omega
  · -- j v4 path, k single: the longer writes cannot be a prefix of the shorter
    have hj2 : (j.writesWith j.tag).length = 2 := by simpa [hjs] using hjlen
    have hk1 : (k.writesWith k.tag).length = 1 := by simpa [hks] using hklen
    omega
  · -- both v4 paths
    have hj2 : (j.writesWith j.tag).length = 2 := by simpa [hjs] using hjlen
    have hk2 : (k.writesWith k.tag).length = 2 := by simpa [hks] using hklen
    have heq : j.writesWith j.tag = k.writesWith k.tag :=
      h.eq_of_length (by omega)
    rcases j with ⟨_ | _, _⟩ | ⟨_ | _, _⟩ | ⟨_ | _, p, id⟩ <;>
      simp [Key.isV4Path] at hjs
    rcases k with ⟨_ | _, _⟩ | ⟨_ | _, _⟩ | ⟨_ | _, q, id'⟩ <;>
      simp [Key.isV4Path] at hks
    simp only [Key.writesWith, Key.rest, Key.payload, Key.tag] at heq
    simp [head] at heq
    simp only [Key.Valid, Prefix.Valid, Family.width] at hj hk
    cases p; cases q
    simp_all
    omega

theorem writes_injective {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (h : j.writes = k.writes) : j = k :=
  prefix_free hj hk (by rw [h]; exact List.prefix_refl _)

/-! ## Room for later keys -/

/-- A key with an unused tag clashes with none of today's keys, whatever follows
its first word. -/
theorem later_key_never_clashes {k : Key} (hk : k.Valid) {tag payload : Nat}
    (new : 6 < tag) (fits : payload < 2 ^ 56) (rest : List Write) :
    ¬ head tag payload :: rest <+: k.writes ∧ ¬ k.writes <+: head tag payload :: rest := by
  have old : k.tag ≤ 6 := by
    rcases k with ⟨_ | _, _⟩ | ⟨_ | _, _⟩ | ⟨_ | _, _, _⟩ <;> simp [Key.tag]
  simp only [Key.writes]
  constructor <;> intro h
  · rcases k with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩
    all_goals
      simp only [Key.writesWith, Key.rest, Key.payload, Key.tag] at h
    all_goals try split at h
    all_goals try split at h
    all_goals simp at h
    all_goals
      try (have hh : head tag payload = head 1 a := by first | exact h | exact h.1
           have := (head_inj fits (payload_lt hk) hh).1; omega)
    all_goals
      try (have hh : head tag payload = head 3 (p.addr * 256 + p.len) := by
             first | exact h | exact h.1
           have := (head_inj fits (payload_lt hk) hh).1; omega)
    all_goals
      try (have hh : head tag payload = head 5 (p.addr * 256 + p.len) := by
             first | exact h | exact h.1
           have := (head_inj fits (payload_lt hk) hh).1; omega)
    all_goals
      try simp [head, shortBlock, longBlock] at h
  · rcases k with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩
    all_goals
      simp only [Key.writesWith, Key.rest, Key.payload, Key.tag] at h
    all_goals try split at h
    all_goals try split at h
    all_goals simp at h
    all_goals
      try (have hh : head 1 a = head tag payload := by first | exact h | exact h.1
           have := (head_inj (payload_lt hk) fits hh).1; omega)
    all_goals
      try (have hh : head 3 (p.addr * 256 + p.len) = head tag payload := by
             first | exact h | exact h.1
           have := (head_inj (payload_lt hk) fits hh).1; omega)
    all_goals
      try (have hh : head 5 (p.addr * 256 + p.len) = head tag payload := by
             first | exact h | exact h.1
           have := (head_inj (payload_lt hk) fits hh).1; omega)
    all_goals
      try simp [head, shortBlock, longBlock] at h

/-! ## Why the tag is there -/

/-- Without tags the address `0.0.0.0` and the prefix `0.0.0.0/0` would feed a hasher the same words. -/
theorem untagged_would_clash :
    (Key.addr .v4 0).payload = (Key.pfx .v4 ⟨0, 0⟩).payload ∧
      (Key.addr .v4 0).rest = (Key.pfx .v4 ⟨0, 0⟩).rest :=
  ⟨rfl, rfl⟩

end Keys

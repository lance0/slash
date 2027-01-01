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

theorem writesWith_long {m : Mix} {tag : Nat} {k : Key} (h : k.isShort = false) :
    k.writesWith m tag = head tag k.payload :: k.rest m := by
  rcases k with ⟨_ | _, _⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩
  · simp [Key.writesWith]
  · simp [Key.writesWith]
  · simp [Key.writesWith, Key.rest]
  · simp [Key.isShort] at h
    simp [Key.writesWith, Key.payload, Key.rest, show ¬ p.len ≤ 64 by omega]
  · simp [Key.writesWith, Key.rest]
  · simp [Key.isShort] at h
    simp [Key.writesWith, Key.payload, Key.rest, show ¬ p.len ≤ 64 by omega]

theorem writesWith_short_length {m : Mix} {tag : Nat} {k : Key} (h : k.isShort = true) :
    (k.writesWith m tag).length = 1 := by
  rcases k with ⟨_ | _, _⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    simp [Key.isShort] at h
  all_goals simp [Key.writesWith, h]

theorem short_writes_equal {m : Mix} {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (hjs : j.isShort = true) (hks : k.isShort = true)
    (h : j.writesWith m j.tag = k.writesWith m k.tag) : j = k := by
  rcases j with ⟨_ | _, _⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
    rcases k with ⟨_ | _, _⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
    simp [Key.isShort, decide_eq_true_eq] at hjs hks
  all_goals simp_all [Key.writesWith]
  · -- pfx / pfx
    obtain ⟨_, hpay, hhi⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
    simp only [Key.payload] at hpay
    have hp := low_zero hj hjs
    have hq := low_zero hk hks
    have ha : p.addr = q.addr := by omega
    have hlen : p.len = q.len := hpay
    cases p; cases q; simp_all
  · -- pfx / path
    obtain ⟨htag, _, _⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
    simp [Key.tag] at htag
  · -- path / pfx
    obtain ⟨htag, _, _⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
    simp [Key.tag] at htag
  · -- path / path
    obtain ⟨_, hpay, hhi⟩ := shortBlock_inj (payload_lt hj) (payload_lt hk) h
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

theorem long_prefix_free (m : Mix) {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (hjs : j.isShort = false) (hks : k.isShort = false)
    (h : j.writesWith m j.tag <+: k.writesWith m k.tag) : j = k := by
  rw [writesWith_long hjs, writesWith_long hks, List.cons_prefix_cons] at h
  obtain ⟨hh, ht⟩ := h
  obtain ⟨tag, payload⟩ := head_inj (payload_lt hj) (payload_lt hk) hh
  have rest : j.rest m = k.rest m := by
    refine ht.eq_of_length ?_
    rcases j with ⟨_ | _, a⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
      rcases k with ⟨_ | _, b⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
      simp [Key.tag] at tag <;> simp [Key.rest] <;> exact m.length_eq ..
  rcases j with ⟨_ | _, a⟩ | ⟨_ | _, ⟨a, l⟩⟩ | ⟨_ | _, ⟨a, l⟩, id⟩ <;>
    rcases k with ⟨_ | _, b⟩ | ⟨_ | _, ⟨b, l'⟩⟩ | ⟨_ | _, ⟨b, l'⟩, id'⟩ <;>
    simp [Key.tag] at tag <;>
    simp only [Key.Valid, Prefix.Valid, Family.width, Key.payload, Key.rest] at * <;>
    first
    | have := m.injective a b (by omega) (by omega) rest
    | have := List.head_eq_of_cons_eq rest
      simp only [Write.u32.injEq] at this
    | have := payload
  all_goals simp
  all_goals omega

/-- The writes of one key never start the writes of another. -/
theorem prefix_free (m : Mix) {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (h : j.writes m <+: k.writes m) : j = k := by
  simp only [Key.writes] at h
  cases hjs : j.isShort with
  | false =>
    cases hks : k.isShort with
    | false => exact long_prefix_free m hj hk hjs hks h
    | true =>
      rw [writesWith_long hjs] at h
      rcases k with ⟨_ | _, _⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
        simp [Key.isShort] at hks
      all_goals
        simp [Key.writesWith, hks, List.cons_prefix_cons] at h
        simp [head, shortBlock] at h
  | true =>
    cases hks : k.isShort with
    | false =>
      rw [writesWith_long hks] at h
      rcases j with ⟨_ | _, _⟩ | ⟨_ | _, p⟩ | ⟨_ | _, p, id⟩ <;>
        simp [Key.isShort] at hjs
      all_goals
        simp [Key.writesWith, hjs, List.cons_prefix_cons] at h
        simp [head, shortBlock] at h
    | true =>
      have hjlen := writesWith_short_length (m := m) (tag := j.tag) hjs
      have hklen := writesWith_short_length (m := m) (tag := k.tag) hks
      have heq : j.writesWith m j.tag = k.writesWith m k.tag :=
        h.eq_of_length (by omega)
      exact short_writes_equal hj hk hjs hks heq

/-- Equal writes mean equal keys, across all six kinds. -/
theorem writes_injective (m : Mix) {j k : Key} (hj : j.Valid) (hk : k.Valid)
    (h : j.writes m = k.writes m) : j = k :=
  prefix_free m hj hk (by rw [h]; exact List.prefix_refl _)

/-! ## Room for later keys -/

/-- A key with an unused tag clashes with none of today's keys, whatever follows
its first word. -/
theorem later_key_never_clashes (m : Mix) {k : Key} (hk : k.Valid) {tag payload : Nat}
    (new : 6 < tag) (fits : payload < 2 ^ 56) (rest : List Write) :
    ¬ head tag payload :: rest <+: k.writes m ∧ ¬ k.writes m <+: head tag payload :: rest := by
  have old : k.tag ≤ 6 := by
    rcases k with ⟨_ | _, _⟩ | ⟨_ | _, _⟩ | ⟨_ | _, _, _⟩ <;> simp [Key.tag]
  simp only [Key.writes]
  constructor <;> intro h
  · cases hks : k.isShort with
    | false =>
      rw [writesWith_long hks, List.cons_prefix_cons] at h
      have := (head_inj fits (payload_lt hk) h.1).1
      omega
    | true =>
      rcases k with ⟨_ | _, _⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
        simp [Key.isShort] at hks
      all_goals
        simp [Key.writesWith, hks, List.cons_prefix_cons] at h
        simp [head, shortBlock] at h
  · cases hks : k.isShort with
    | false =>
      rw [writesWith_long hks, List.cons_prefix_cons] at h
      have := (head_inj (payload_lt hk) fits h.1).1
      omega
    | true =>
      rcases k with ⟨_ | _, _⟩ | ⟨_ | _, q⟩ | ⟨_ | _, q, id'⟩ <;>
        simp [Key.isShort] at hks
      all_goals
        simp [Key.writesWith, hks, List.cons_prefix_cons] at h
        simp [head, shortBlock] at h

/-! ## Why the tag is there -/

/-- Without tags the address `0.0.0.0` and the prefix `0.0.0.0/0` would feed a hasher the same words. -/
theorem untagged_would_clash :
    (Key.addr .v4 0).payload = (Key.pfx .v4 ⟨0, 0⟩).payload ∧
      ∀ m, (Key.addr .v4 0).rest m = (Key.pfx .v4 ⟨0, 0⟩).rest m :=
  ⟨rfl, fun _ => rfl⟩

end Keys

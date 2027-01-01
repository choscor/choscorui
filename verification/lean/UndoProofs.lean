import UndoHistory

namespace UndoHistory

variable {α : Type}

structure Consistent (w : World α) (base : Document α) : Prop where
  bounded : w.stack.applied ≤ w.stack.groups.length
  document : w.document =
    base ++ (w.stack.groups.take w.stack.applied).flatten ++ w.stack.openEdits
  saved : ∀ index, w.stack.clean = some index →
    index ≤ w.stack.groups.length ∧
      w.saved = base ++ (w.stack.groups.take index).flatten

theorem flatten_take_succ {groups : List (List α)} {k : Nat} (inside : k < groups.length) :
    (groups.take (k + 1)).flatten = (groups.take k).flatten ++ groups[k] := by
  rw [List.take_succ_eq_append_getElem inside, List.flatten_append]
  exact congrArg _ (by rw [List.flatten_cons, List.flatten_nil, List.append_nil])

theorem take_drops_suffix (before after : List α) :
    (before ++ after).take ((before ++ after).length - after.length) = before := by
  rw [List.length_append, Nat.add_sub_cancel]
  exact List.take_left

theorem commit_consistent {s : Stack α} {document saved base : Document α} {group : List α}
    (h : Consistent ⟨{ s with opened := none }, document, saved⟩ base) :
    ∃ base', Consistent ⟨{ s with opened := none }.commit group, document ++ group, saved⟩ base' := by
  obtain ⟨bounded, doc, sav⟩ := h
  simp only [Stack.openEdits, Option.map_none, Option.getD_none, List.append_nil] at doc bounded sav
  have keptLength : (s.groups.take s.applied).length = s.applied := by
    rw [List.length_take]; omega
  unfold Stack.commit
  simp only
  split
  case isFalse small =>
    refine ⟨base, ⟨?_, ?_, ?_⟩⟩
    · simp [keptLength]
    · simp only [Stack.openEdits, Option.map_none, Option.getD_none, List.append_nil]
      rw [List.take_of_length_le (by simp [keptLength]), doc]
      simp
    · intro index isSome
      simp only [Option.filter_eq_some_iff, decide_eq_true_eq] at isSome
      obtain ⟨cleanAt, le⟩ := isSome
      refine ⟨by simp [keptLength]; omega, ?_⟩
      rw [(sav index cleanAt).2, List.take_append_of_le_length (by omega),
        List.take_take, Nat.min_eq_left le]
  case isTrue big =>
    generalize keptEq : s.groups.take s.applied ++ [group] = kept at *
    have keptLen : kept.length = s.applied + 1 := by rw [← keptEq]; simp [keptLength]
    match kept, keptLen with
    | head :: tail, keptLen =>
      have tailLen : tail.length = s.applied := by simpa using keptLen
      refine ⟨base ++ head, ⟨?_, ?_, ?_⟩⟩
      · simp [tailLen]
      · simp only [Stack.openEdits, Option.map_none, Option.getD_none, List.append_nil,
          List.tail_cons]
        rw [List.take_of_length_le (by omega), doc, List.append_assoc, List.append_assoc]
        congr 1
        have := congrArg List.flatten keptEq
        simpa using this
      · intro index isSome
        simp only [Option.bind_eq_some_iff, Option.filter_eq_some_iff, decide_eq_true_eq] at isSome
        obtain ⟨before, ⟨cleanAt, le⟩, shifted⟩ := isSome
        split at shifted
        · contradiction
        · rename_i nonzero
          simp only [Option.some.injEq] at shifted
          obtain ⟨k, rfl⟩ : ∃ k, before = k + 1 := ⟨before - 1, by omega⟩
          simp only [Nat.add_sub_cancel] at shifted
          subst shifted
          refine ⟨by simp [tailLen]; omega, ?_⟩
          have same : (head :: tail).take (k + 1) = s.groups.take (k + 1) := by
            rw [← keptEq, List.take_append_of_le_length (by omega), List.take_take,
              Nat.min_eq_left le]
          rw [(sav _ cleanAt).2, ← same]
          simp

theorem push_consistent {w : World α} {base : Document α} (edit : α) (h : Consistent w base) :
    ∃ base', Consistent ⟨w.stack.push edit, w.document ++ [edit], w.saved⟩ base' := by
  obtain ⟨s, document, saved⟩ := w
  unfold Stack.push
  cases isOpen : s.opened with
  | some group =>
    obtain ⟨edits, depth⟩ := group
    obtain ⟨bounded, doc, sav⟩ := h
    refine ⟨base, ⟨bounded, ?_, sav⟩⟩
    simp only [Stack.openEdits, isOpen, Option.map_some, Option.getD_some] at doc ⊢
    rw [doc]; simp
  | none =>
    have same : s = { s with opened := none } := by cases s; simp_all
    rw [same] at h
    obtain ⟨base', bounded, doc, sav⟩ := commit_consistent (group := [edit]) h
    rw [← same] at bounded doc sav
    exact ⟨base', bounded, doc, sav⟩

theorem step_consistent {w : World α} {base : Document α} (operation : Operation α)
    (h : Consistent w base) : ∃ base', Consistent (step w operation) base' := by
  cases operation with
  | push edit => exact push_consistent edit h
  | pushMerging edit =>
    simp only [step]
    split
    case isFalse => exact push_consistent edit h
    case isTrue merges =>
      obtain ⟨bounded, doc, sav⟩ := h
      simp only [Stack.canMerge, Bool.and_eq_true, beq_iff_eq, bne_iff_ne, ne_eq,
        Bool.not_eq_true', List.isEmpty_eq_false_iff, Option.isNone_iff_eq_none] at merges
      obtain ⟨⟨⟨⟨isOpen, _⟩, newest⟩, notClean⟩, nonempty⟩ := merges
      obtain ⟨front, last, groupsEq⟩ : ∃ front last, w.stack.groups = front ++ [last] :=
        ⟨_, _, (List.dropLast_concat_getLast nonempty).symm⟩
      refine ⟨base, ⟨?_, ?_, ?_⟩⟩
      · simp [Stack.merge, groupsEq, newest]
      · simp only [Stack.openEdits, isOpen, Option.map_none, Option.getD_none,
          List.append_nil] at doc
        simp only [Stack.merge, Stack.openEdits, isOpen, Option.map_none, Option.getD_none,
          List.append_nil]
        rw [doc, newest, groupsEq]
        rw [List.take_of_length_le (by simp), List.take_of_length_le (by simp)]
        simp
      · intro index cleanAt
        simp only [Stack.merge] at cleanAt ⊢
        obtain ⟨le, savedEq⟩ := sav index cleanAt
        have differs : index ≠ w.stack.applied := by
          intro equal; exact notClean (equal ▸ cleanAt)
        have short : index ≤ front.length := by
          rw [newest] at differs
          simp [groupsEq] at le differs
          omega
        refine ⟨by simp [groupsEq]; omega, ?_⟩
        rw [savedEq, groupsEq]
        simp [List.take_append_of_le_length short]
  | breakMerge => exact ⟨base, h.bounded, h.document, h.saved⟩
  | beginGroup =>
    refine ⟨base, h.bounded, ?_, h.saved⟩
    have doc := h.document
    simp only [step, Stack.openEdits] at doc ⊢
    cases isOpen : w.stack.opened <;> simp_all
  | endGroup =>
    simp only [step]
    unfold Stack.endGroup
    split
    case h_1 => exact ⟨base, h⟩
    case h_2 edits depth isOpen =>
      split
      · refine ⟨base, h.bounded, ?_, h.saved⟩
        have doc := h.document
        simp only [Stack.openEdits, isOpen] at doc ⊢
        simpa using doc
      · split
        · rename_i isEmpty
          refine ⟨base, h.bounded, ?_, h.saved⟩
          have doc := h.document
          simp only [List.isEmpty_iff] at isEmpty
          simp only [Stack.openEdits, isOpen, isEmpty] at doc ⊢
          simpa using doc
        · have doc := h.document
          simp only [Stack.openEdits, isOpen, Option.map_some, Option.getD_some] at doc
          have closed : Consistent
              ⟨{ w.stack with opened := none },
                base ++ (w.stack.groups.take w.stack.applied).flatten, w.saved⟩ base :=
            ⟨h.bounded, by simp [Stack.openEdits], h.saved⟩
          obtain ⟨base', bounded, doc', sav⟩ := commit_consistent (group := edits) closed
          refine ⟨base', bounded, ?_, sav⟩
          rw [← doc] at doc'
          exact doc'
  | undo =>
    simp only [step]
    split
    case isFalse => exact ⟨base, h⟩
    case isTrue can =>
      simp only [Stack.canUndo, Bool.and_eq_true, Option.isNone_iff_eq_none, bne_iff_ne,
        ne_eq] at can
      obtain ⟨isOpen, nonzero⟩ := can
      obtain ⟨bounded, doc, sav⟩ := h
      refine ⟨base, ⟨by simp only; omega, ?_, sav⟩⟩
      obtain ⟨k, appliedEq⟩ : ∃ k, w.stack.applied = k + 1 := ⟨w.stack.applied - 1, by omega⟩
      have inside : k < w.stack.groups.length := by omega
      simp only [Stack.openEdits, isOpen, Option.map_none, Option.getD_none,
        List.append_nil] at doc ⊢
      have undone : undoneGroup w.stack = w.stack.groups[k] := by
        rw [undoneGroup, appliedEq, Nat.add_sub_cancel, List.getElem?_eq_getElem inside,
          Option.getD_some]
      rw [undone, doc, appliedEq, flatten_take_succ inside, ← List.append_assoc,
        take_drops_suffix, Nat.add_sub_cancel]
  | redo =>
    simp only [step]
    split
    case isFalse => exact ⟨base, h⟩
    case isTrue can =>
      simp only [Stack.canRedo, Bool.and_eq_true, Option.isNone_iff_eq_none,
        decide_eq_true_eq] at can
      obtain ⟨isOpen, inside⟩ := can
      obtain ⟨bounded, doc, sav⟩ := h
      refine ⟨base, ⟨inside, ?_, sav⟩⟩
      simp only [Stack.openEdits, isOpen, Option.map_none, Option.getD_none,
        List.append_nil] at doc ⊢
      rw [doc, redoneGroup, List.getElem?_eq_getElem inside, Option.getD_some,
        flatten_take_succ inside, List.append_assoc]
  | setClean =>
    obtain ⟨bounded, doc, sav⟩ := h
    refine ⟨base, ⟨bounded, doc, ?_⟩⟩
    intro index cleanAt
    simp only [step, Stack.setClean] at cleanAt ⊢
    split at cleanAt
    · rename_i isEmpty
      simp only [Option.some.injEq] at cleanAt
      subst cleanAt
      simp only [List.isEmpty_iff] at isEmpty
      exact ⟨bounded, by rw [doc, isEmpty]; simp⟩
    · contradiction
  | clear =>
    refine ⟨w.document, ⟨by simp [step], by simp [step, Stack.openEdits], ?_⟩⟩
    intro index cleanAt
    simp_all [step]

theorem run_consistent (operations : List (Operation α)) {w : World α} {base : Document α}
    (h : Consistent w base) : ∃ base', Consistent (run w operations) base' := by
  induction operations generalizing w base with
  | nil => exact ⟨base, h⟩
  | cons operation rest hypothesis =>
    obtain ⟨_, next⟩ := step_consistent operation h
    exact hypothesis next

theorem start_consistent (limit : Nat) : Consistent (start limit : World α) [] := by
  refine ⟨by simp [start], by simp [start, Stack.openEdits], ?_⟩
  intro index cleanAt
  simp_all [start]

theorem clean_means_saved (limit : Nat) (operations : List (Operation α))
    (clean : (run (start limit) operations).stack.isClean = true) :
    (run (start limit) operations).document = (run (start limit) operations).saved := by
  obtain ⟨base, _, doc, sav⟩ := run_consistent operations (start_consistent limit)
  simp only [Stack.isClean, Bool.and_eq_true, beq_iff_eq, Option.isNone_iff_eq_none] at clean
  rw [doc, (sav _ clean.1).2]
  simp [Stack.openEdits, clean.2]

theorem redo_reverses_undo (limit : Nat) (operations : List (Operation α))
    (can : (run (start limit) operations).stack.canUndo = true) :
    (step (step (run (start limit) operations) .undo) .redo).document =
      (run (start limit) operations).document := by
  obtain ⟨base, bounded, doc, _⟩ := run_consistent operations (start_consistent limit)
  generalize run (start limit) operations = w at *
  simp only [Stack.canUndo, Bool.and_eq_true, Option.isNone_iff_eq_none, bne_iff_ne,
    ne_eq] at can
  obtain ⟨isOpen, nonzero⟩ := can
  obtain ⟨k, appliedEq⟩ : ∃ k, w.stack.applied = k + 1 := ⟨w.stack.applied - 1, by omega⟩
  have inside : k < w.stack.groups.length := by omega
  simp only [Stack.openEdits, isOpen, Option.map_none, Option.getD_none,
    List.append_nil] at doc
  have undone : undoneGroup w.stack = w.stack.groups[k] := by
    rw [undoneGroup, appliedEq, Nat.add_sub_cancel, List.getElem?_eq_getElem inside,
      Option.getD_some]
  have whole : w.document = (base ++ (w.stack.groups.take k).flatten) ++ w.stack.groups[k] := by
    rw [doc, appliedEq, flatten_take_succ inside, List.append_assoc]
  have undoes : w.stack.canUndo = true := by simp [Stack.canUndo, isOpen, appliedEq]
  simp only [step, undoes, ite_true, Stack.canRedo, isOpen, Option.isNone_none, Bool.true_and,
    appliedEq, Nat.add_sub_cancel, inside, decide_true, redoneGroup,
    List.getElem?_eq_getElem inside, Option.getD_some, undone]
  rw [whole, take_drops_suffix]

theorem newest_group_is_committed {s : Stack α} {group : List α} (positive : 0 < s.limit)
    (bounded : s.applied ≤ s.groups.length) :
    (s.commit group).applied ≠ 0 ∧ undoneGroup (s.commit group) = group := by
  have keptLength : (s.groups.take s.applied).length = s.applied := by
    rw [List.length_take]; omega
  unfold Stack.commit
  simp only
  split
  case isFalse => simp [undoneGroup, keptLength]
  case isTrue big =>
    simp only [List.length_append, keptLength, List.length_singleton] at big
    refine ⟨by simp only; omega, ?_⟩
    simp only [undoneGroup, List.getElem?_tail]
    rw [Nat.sub_add_cancel (by omega), List.getElem?_append_right (by omega), keptLength]
    simp

theorem limit_is_constant (w : World α) (operation : Operation α) :
    (step w operation).stack.limit = w.stack.limit := by
  cases operation <;>
    simp only [step, Stack.push, Stack.merge, Stack.endGroup, Stack.setClean] <;>
    repeat' split
  all_goals first | rfl | (simp only [Stack.commit]; split <;> rfl)

theorem run_keeps_limit (operations : List (Operation α)) (w : World α) :
    (run w operations).stack.limit = w.stack.limit := by
  induction operations generalizing w with
  | nil => rfl
  | cons operation rest hypothesis =>
    exact (hypothesis (step w operation)).trans (limit_is_constant w operation)

theorem undo_reverses_push (limit : Nat) (operations : List (Operation α)) (edit : α)
    (positive : 0 < limit)
    (closed : (run (start limit) operations).stack.opened = none) :
    (step (step (run (start limit) operations) (.push edit)) .undo).document =
      (run (start limit) operations).document := by
  obtain ⟨_, bounded, _, _⟩ := run_consistent operations (start_consistent (α := α) limit)
  have limited := run_keeps_limit operations (start limit)
  generalize run (start limit) operations = w at *
  have room : 0 < w.stack.limit := by rw [limited]; exact positive
  obtain ⟨nonzero, newest⟩ := newest_group_is_committed (group := [edit]) room bounded
  have stillClosed : (w.stack.commit [edit]).opened = none := by
    simp only [Stack.commit]; split <;> exact closed
  simp only [step, Stack.push, closed, Stack.canUndo, stillClosed]
  simp only [undoneGroup] at newest
  simp [nonzero, undoneGroup, newest]

theorem commit_respects_limit {s : Stack α} {group : List α}
    (within : s.groups.length ≤ s.limit) :
    (s.commit group).groups.length ≤ (s.commit group).limit := by
  simp only [Stack.commit]
  split <;> simp_all [List.length_take] <;> omega

theorem step_respects_limit {w : World α} (operation : Operation α)
    (within : w.stack.groups.length ≤ w.stack.limit) :
    (step w operation).stack.groups.length ≤ (step w operation).stack.limit := by
  have pushed (edit : α) : (w.stack.push edit).groups.length ≤ (w.stack.push edit).limit := by
    unfold Stack.push
    split
    · exact within
    · exact commit_respects_limit within
  cases operation with
  | push edit => exact pushed edit
  | pushMerging edit =>
    simp only [step]
    split
    · rename_i merges
      simp only [Stack.canMerge, Bool.and_eq_true, Bool.not_eq_true',
        List.isEmpty_eq_false_iff] at merges
      have some : 0 < w.stack.groups.length := List.length_pos_iff.mpr merges.2
      simp only [Stack.merge, List.length_append, List.length_dropLast, List.length_singleton]
      omega
    · exact pushed edit
  | endGroup =>
    simp only [step, Stack.endGroup]
    split
    · exact within
    · split
      · exact within
      · split
        · exact within
        · exact commit_respects_limit (s := { w.stack with opened := none }) within
  | undo => simp only [step]; split <;> exact within
  | redo => simp only [step]; split <;> exact within
  | clear => simp [step]
  | breakMerge => exact within
  | beginGroup => exact within
  | setClean => exact within

theorem history_respects_limit (limit : Nat) (operations : List (Operation α)) :
    (run (start limit) operations).stack.groups.length ≤ limit := by
  have general (w : World α) (within : w.stack.groups.length ≤ w.stack.limit) :
      (run w operations).stack.groups.length ≤ (run w operations).stack.limit := by
    induction operations generalizing w with
    | nil => exact within
    | cons operation rest hypothesis => exact hypothesis _ (step_respects_limit operation within)
  have result := general (start limit) (by simp [start])
  rw [run_keeps_limit] at result
  exact result

end UndoHistory

#print axioms UndoHistory.clean_means_saved
#print axioms UndoHistory.redo_reverses_undo
#print axioms UndoHistory.undo_reverses_push
#print axioms UndoHistory.history_respects_limit

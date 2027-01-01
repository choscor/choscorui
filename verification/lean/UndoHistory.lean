namespace UndoHistory

abbrev Document (α : Type) := List α

structure Stack (α : Type) where
  groups : List (List α) := []
  applied : Nat := 0
  limit : Nat
  clean : Option Nat := some 0
  opened : Option (List α × Nat) := none
  mergeable : Bool := false

structure World (α : Type) where
  stack : Stack α
  document : Document α := []
  saved : Document α := []

inductive Operation (α : Type) where
  | push (edit : α)
  | pushMerging (edit : α)
  | breakMerge
  | beginGroup
  | endGroup
  | undo
  | redo
  | setClean
  | clear
  deriving Repr

variable {α : Type}

namespace Stack

def openEdits (s : Stack α) : List α := (s.opened.map (·.1)).getD []

def commit (s : Stack α) (group : List α) : Stack α :=
  let kept := s.groups.take s.applied ++ [group]
  let clean := s.clean.filter (· ≤ s.applied)
  if kept.length > s.limit then
    { s with
      groups := kept.tail
      clean := clean.bind fun index => if index = 0 then none else some (index - 1) }
  else
    { s with groups := kept, applied := s.applied + 1, clean := clean }

def push (s : Stack α) (edit : α) : Stack α :=
  match s.opened with
  | some (edits, depth) => { s with opened := some (edits ++ [edit], depth) }
  | none => { s.commit [edit] with mergeable := true }

def canMerge (s : Stack α) : Bool :=
  s.opened.isNone && s.mergeable && s.applied == s.groups.length
    && s.clean != some s.applied && !s.groups.isEmpty

def merge (s : Stack α) (edit : α) : Stack α :=
  { s with groups := s.groups.dropLast ++ [(s.groups.getLast?.getD []) ++ [edit]] }

def isClean (s : Stack α) : Bool := s.clean == some s.applied && s.opened.isNone

def canUndo (s : Stack α) : Bool := s.opened.isNone && s.applied != 0

def canRedo (s : Stack α) : Bool := s.opened.isNone && s.applied < s.groups.length

def setClean (s : Stack α) : Stack α :=
  { s with
    clean := if s.openEdits.isEmpty then some s.applied else none
    mergeable := false }

def endGroup (s : Stack α) : Stack α :=
  match s.opened with
  | none => s
  | some (edits, depth) =>
    if depth > 1 then { s with opened := some (edits, depth - 1) }
    else if edits.isEmpty then { s with opened := none }
    else { ({ s with opened := none }).commit edits with mergeable := false }

end Stack

def undoneGroup (s : Stack α) : List α := (s.groups[s.applied - 1]?).getD []

def redoneGroup (s : Stack α) : List α := (s.groups[s.applied]?).getD []

def step (w : World α) : Operation α → World α
  | .push edit =>
    { w with stack := w.stack.push edit, document := w.document ++ [edit] }
  | .pushMerging edit =>
    { w with
      stack := if w.stack.canMerge then w.stack.merge edit else w.stack.push edit
      document := w.document ++ [edit] }
  | .breakMerge => { w with stack := { w.stack with mergeable := false } }
  | .beginGroup =>
    { w with stack := { w.stack with
        opened := match w.stack.opened with
          | some (edits, depth) => some (edits, depth + 1)
          | none => some ([], 1) } }
  | .endGroup => { w with stack := w.stack.endGroup }
  | .undo =>
    if w.stack.canUndo then
      { w with
        stack := { w.stack with applied := w.stack.applied - 1, mergeable := false }
        document := w.document.take (w.document.length - (undoneGroup w.stack).length) }
    else w
  | .redo =>
    if w.stack.canRedo then
      { w with
        stack := { w.stack with applied := w.stack.applied + 1, mergeable := false }
        document := w.document ++ redoneGroup w.stack }
    else w
  | .setClean => { w with stack := w.stack.setClean, saved := w.document }
  | .clear => { stack := { limit := w.stack.limit }, document := w.document, saved := w.document }

def start (limit : Nat) : World α := { stack := { limit := limit } }

def run (w : World α) (operations : List (Operation α)) : World α := operations.foldl step w

end UndoHistory

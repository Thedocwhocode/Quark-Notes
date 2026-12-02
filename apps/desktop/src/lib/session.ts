// Counts the times this window asked to lock the vault. Work that started
// before a lock and ends after it (an answer from the local model, say)
// compares the count and drops its result, so nothing made for the vault
// that was open lands on a board after it was locked.
let locks = 0;

export const vaultLocks = {
  /** How many locks this window has asked for so far. */
  now: (): number => locks,
  /** Called as a lock is asked for, before the vault answers. */
  mark: (): void => {
    locks += 1;
  },
};

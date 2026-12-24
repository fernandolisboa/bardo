-- A run ahead through posting (#510, docs/spec/run-ahead.md).

-- What the user accepted under the posting statement, JSON: when, which
-- statement, the accounts it named and those left out since. NULL for one
-- that posts nothing.
ALTER TABLE run_ahead ADD COLUMN posting TEXT;

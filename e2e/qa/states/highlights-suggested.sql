-- Every highlight that a search found waits for a decision.
UPDATE highlight SET state = 'suggested' WHERE origin = 'suggested';

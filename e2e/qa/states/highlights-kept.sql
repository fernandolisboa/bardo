-- Every highlight that was only suggested is kept.
UPDATE highlight SET state = 'kept' WHERE state = 'suggested';

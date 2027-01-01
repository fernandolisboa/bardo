-- Drafts first on the channel, each new clip checked by itself, and the first scene on Seedance.
UPDATE channel SET clip_drafts = 1, reviews = 'clips' WHERE name = 'Space Archives';
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-5/1080p' WHERE position = 0;

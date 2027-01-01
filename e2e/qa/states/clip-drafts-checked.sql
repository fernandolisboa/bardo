-- Drafts first on the channel, each new clip checked by itself, the first scene on Seedance 2.5 and the third on Seedance 2.6.
UPDATE channel SET clip_drafts = 1, reviews = 'clips' WHERE name = 'Space Archives';
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-5/1080p' WHERE position = 0;
UPDATE scene SET clip_provider = 'byteplus', clip_model = 'seedance-2-6/1080p' WHERE position = 2;

-- The two first candidates of the video's media have files with a recording.
UPDATE media_candidate SET file = 'https://upload.wikimedia.org/wikipedia/commons/d/d7/antenna.jpg' WHERE title = 'Deep space antenna, Goldstone';
UPDATE media_candidate SET file = 'https://images-assets.nasa.gov/video/launch-pad/launch-pad~orig.mp4' WHERE title = 'Launch pad at dawn';

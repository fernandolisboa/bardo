-- The second photo of the lamp was cut out, and the cutout waits to be chosen.
-- Written by write.py.

INSERT INTO product_cutout (image_id, picture, doubts, made_at)
SELECT second.id, first.image, '', unixepoch() * 1000 FROM product_image second
JOIN product_image first ON first.product_id = second.product_id AND first.position = 0
WHERE second.position = 1 AND second.product_id IN (SELECT product_id FROM video_project WHERE title = 'The lamp that makes your desk a set');

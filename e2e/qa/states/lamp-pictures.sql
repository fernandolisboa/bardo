-- The lamp cut out, in a photo too small for the frame, and its app on a phone.
-- Written by write.py.

UPDATE product_image SET kind = 'photo', image = bytes_of('e2e/qa/states/media/lamp-cut-out.png'), format = 'image/png', width = 1200, height = 1600, see_through = 1, cutout = NULL WHERE product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp') AND position = 0;
UPDATE product_image SET kind = 'photo', image = bytes_of('e2e/qa/states/media/lamp-small.jpg'), format = 'image/jpeg', width = 600, height = 600, see_through = 0, cutout = NULL WHERE product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp') AND position = 1;
INSERT INTO product_image (id, product_id, position, kind, image, format, width, height, confirmed_at, see_through)
SELECT new_id(), product_id, 2, 'screen', bytes_of('e2e/qa/states/media/lamp-phone.png'), 'image/png', 1080, 2340, confirmed_at, 0 FROM product_image WHERE product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp') AND position = 0;

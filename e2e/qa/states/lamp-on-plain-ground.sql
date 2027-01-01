-- The lamp alone on a plain ground, which Bardo can cut out.
-- Written by write.py.

UPDATE product_image SET kind = 'photo', image = bytes_of('e2e/qa/states/media/lamp-on-plain-ground.png'), format = 'image/png', width = 1200, height = 1600, see_through = 0, cutout = NULL WHERE product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp') AND position = 0;

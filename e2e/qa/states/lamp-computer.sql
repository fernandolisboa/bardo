-- The lamp's second picture is its app on a computer.
-- Written by write.py.

UPDATE product_image SET kind = 'screen', image = bytes_of('e2e/qa/states/media/lamp-computer.png'), format = 'image/png', width = 1920, height = 1080, see_through = 0, cutout = NULL WHERE product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp') AND position = 1;

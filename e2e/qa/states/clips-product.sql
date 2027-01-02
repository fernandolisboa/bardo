-- The video is of a product, which two of its scenes show.
UPDATE video_project SET product_id = (SELECT id FROM product WHERE name = 'Orbit Desk Lamp') WHERE title = 'The probe that never came back';
UPDATE scene SET kind = 'product_in_use', product_checks = '1,0,' || image_generation_id || ',-' WHERE position = 1;
UPDATE scene SET kind = 'product_in_use', product_checks = '1,0,-,-' WHERE position = 0;

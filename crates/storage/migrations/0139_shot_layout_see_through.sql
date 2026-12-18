-- Product shots follow an image's kind and its real transparency (#320).
--
-- A composed picture records the layout its image was set in: a look
-- names none until the user picks one, so the layout follows the image's
-- kind and whether it is cut out, and both may change after the picture
-- was made. NULL for a picture made before this, which is composed again,
-- for free.
ALTER TABLE scene ADD COLUMN shot_layout TEXT;

-- Whether any pixel of a product's image is see-through, decided once
-- from its pixels and kept with it: a file may declare transparency and
-- have none. NULL for an image kept before this, until Bardo reads it.
ALTER TABLE product_image ADD COLUMN see_through INTEGER;
ALTER TABLE product_concept ADD COLUMN see_through INTEGER;

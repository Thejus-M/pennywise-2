-- A linked receipt's category is worked out from the receipt now
-- (derive.rs, cat_source 'bill'). The copies kept as guesses went stale when
-- the receipt was unlinked or changed.
DELETE FROM category_guess WHERE model = 'bill';

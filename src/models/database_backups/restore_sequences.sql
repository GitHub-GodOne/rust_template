CREATE TEMP TABLE backup_owned_sequence ON COMMIT DROP AS
SELECT s.oid, false AS restored
FROM pg_catalog.pg_depend AS d
JOIN pg_catalog.pg_class AS s ON s.oid = d.objid AND s.relkind = 'S'
WHERE d.classid = 'pg_catalog.pg_class'::regclass
  AND d.refclassid = 'pg_catalog.pg_class'::regclass
  AND d.deptype IN ('a', 'i')
  AND d.refobjsubid > 0
  AND d.refobjid IN (/* selected tables */);

CREATE FUNCTION pg_temp.restore_owned_sequence(sequence_name text, saved_value bigint, was_called boolean)
RETURNS void LANGUAGE plpgsql AS $body$
DECLARE
    target regclass := pg_catalog.to_regclass(sequence_name);
BEGIN
    UPDATE pg_temp.backup_owned_sequence SET restored = true WHERE oid = target;
    IF FOUND THEN
        PERFORM pg_catalog.setval(target, saved_value, was_called);
    END IF;
END
$body$;


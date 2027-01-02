# Puts one defect at a time into the reading of the keychains, and says which the test finds.
import subprocess
path = 'src/sys/keychain.rs'
was = open(path).read()
for name, old, new in [
    ('none', '', ''),
    ('the policy is not read', 'policy != Some(Some(false))', 'true'),
    ('the name of the policy is not read', 'name.is_none_or(|name| names.of_servers.is(name))', '{ let _ = name; true }'),
    ('a bound is not seen', 'is_bounded: has_more ||', 'is_bounded: (has_more && false) ||'),
    ('the error that passes is a bound', '    value(&names.allowed_error);\n', ''),
    ('the result is not read', 'says: Says::of(says.map(number)),', 'says: { let _ = says.map(number); Says::Root },'),
    ('a certificate has always signed itself', '= has_signed_itself(certificate);', '= has_signed_itself(certificate) || true;'),
    ('a certificate has never signed itself', '= has_signed_itself(certificate);', '= has_signed_itself(certificate) && false;'),
    ('the list of the administrator is not read', 'known.by_admin = settings(certificate, domain, &names)', 'known.by_admin = settings(certificate, domain, &names).filter(|_| false)'),
    ('those of the system are not its own', 'known.is_of_system = true', 'known.is_of_system = false'),
]:
    assert not old or was.count(old) == 1, name
    open(path, 'w').write(was.replace(old, new) if old else was)
    run = subprocess.run(['cargo', 'test', '-q', '--', '--ignored', '--nocapture'], capture_output=True, text=True)
    said = [line for line in (run.stdout + run.stderr).split('\n') if line.startswith(('error', '["', 'it is')) or 'panicked' in line]
    print('passes' if run.returncode == 0 else 'seen  ', '|', name, '|', said[:3], flush=True)
open(path, 'w').write(was)

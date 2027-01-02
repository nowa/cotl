# Prints the frames of the thread that crashed, from the newest reports of the system.
import glob, json, os
files = glob.glob('/Library/Logs/DiagnosticReports/shim*') + glob.glob(os.path.expanduser('~/Library/Logs/DiagnosticReports/shim*'))
for path in sorted(files, key=os.path.getmtime)[-3:]:
    text = open(path).read(); head, _, body = text.partition('\n')
    try: said = json.loads(body)
    except ValueError: print(text[:3000]); continue
    print(path, said.get('exception'), said.get('asi'))
    names = [image.get('name', '?') for image in said['usedImages']]
    for thread in said['threads']:
        if thread.get('triggered'):
            for frame in thread['frames'][:25]: print('  ', names[frame['imageIndex']], frame.get('symbol', '?'), frame.get('symbolLocation'))

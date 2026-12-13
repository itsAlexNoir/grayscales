"""Fails on iPad text without Spanish, or an app over the 40 MB budget."""
import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

root = pathlib.Path(__file__).resolve().parent.parent
out = pathlib.Path(sys.argv[1])
NS = '{urn:oasis:names:tc:xliff:document:1.2}'

missing = []
for xliff in out.glob('l10n/**/es.xliff'):
    for part in ET.parse(xliff).getroot().findall(NS + 'file'):
        table = 'InfoPlist' if part.get('original').endswith('InfoPlist.strings') else 'Localizable'
        catalog = json.loads((root / f'app/iosApp/Grayscales/{table}.xcstrings').read_text())
        for unit in part.iter(NS + 'trans-unit'):
            key = unit.get('id')
            words = re.sub(r'%(\d\$)?l*[@df]|HSB|RGB|PNG|JPEG', '', key)
            # The name, symbols and numbers read the same in both.
            if key != 'CFBundleName' and re.search('[A-Za-z]{2}', words) \
                    and 'es' not in catalog['strings'].get(key, {}).get('localizations', {}):
                missing.append(key)
if not list(out.glob('l10n/**/es.xliff')):
    sys.exit('no iPad text was exported')
if missing:
    sys.exit(f'iPad text without Spanish: {missing}')

apk = root / 'app/androidApp/app/build/outputs/apk/release/app-release.apk'
mac = out / 'mac/Build/Products/Release-maccatalyst/Grayscales.app'
ipad = out / 'ios/Build/Products/Release-iphoneos/Grayscales.app'
sizes = {
    'Android APK': apk.stat().st_size,
    'iPad app': sum(f.stat().st_size for f in ipad.rglob('*') if f.is_file()),
    'Mac app': sum(f.stat().st_size for f in mac.rglob('*') if f.is_file()),
}
for name, size in sizes.items():
    print(f'{name}: {size / 1e6:.1f} MB')
    if size > 40e6:
        sys.exit(f'{name} is over 40 MB')

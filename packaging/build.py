#!/usr/bin/env python3
"""Build local x86_64 Flatpak/AppImage bundles; never install or publish."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import time
import tomllib
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
WORK = ROOT / 'target/packaging'
DIST = ROOT / 'dist'
APP_ID = 'org.bezziator.Editor'
BRANCH = '50'
VERSION = tomllib.loads((ROOT / 'Cargo.toml').read_text())['workspace']['package']['version']
TOOL_URL = 'https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage'
TOOL_SHA256 = 'ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0'
RUNTIME_URL = 'https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64'
RUNTIME_SHA256 = '2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d'

def run(*args, **kwargs):
    print('+', ' '.join(map(str, args)), flush=True)
    return subprocess.run(list(map(str, args)), cwd=ROOT, check=True, **kwargs)

def output(*args):
    return subprocess.check_output(list(map(str, args)), cwd=ROOT, text=True).strip()

def copy(source, dest):
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, dest)

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def fresh(path):
    if path.exists():
        path.rename(path.with_name(path.name + '-previous-' + str(time.time_ns())))

def sdk_build(jobs):
    sdk = WORK / 'sdk'
    if not (sdk / 'metadata').exists():
        run('flatpak', 'build-init', sdk, APP_ID, 'org.gnome.Sdk', 'org.gnome.Platform', BRANCH)
    toolchain = Path(output('rustup', 'which', 'cargo')).parent
    cache = Path(os.environ.get('CARGO_HOME', Path.home() / '.cargo'))
    # Reuse the local target directory; no duplicated dependency tree is needed.
    run('flatpak', 'build', '--unshare=network', f'--filesystem={ROOT}',
        f'--filesystem={toolchain.parent}:ro', f'--filesystem={cache}:ro',
        f'--env=PATH={toolchain}:/usr/bin', f'--env=CARGO_HOME={cache}',
        f'--env=CARGO_BUILD_JOBS={jobs}',
        f'--env=CARGO_TARGET_DIR={ROOT / "target"}', sdk,
        toolchain / 'cargo', 'build', '--manifest-path', ROOT / 'Cargo.toml',
        '--release', '--locked', '--offline', '-p', 'bezziator-app')
    return sdk

def payload(prefix):
    copy(ROOT / 'target/release/bezziator-app', prefix / 'bin/bezziator-app')
    run('strip', '--strip-unneeded', prefix / 'bin/bezziator-app')
    for suffix, folder in [('.desktop', 'applications'), ('.metainfo.xml', 'metainfo')]:
        copy(ROOT / 'packaging' / (APP_ID + suffix), prefix / 'share' / folder / (APP_ID + suffix))
    copy(ROOT / 'assets/appicon.svg', prefix / 'share/icons/hicolor/scalable/apps' / (APP_ID + '.svg'))
    for size in [32, 64, 128, 256, 512]:
        copy(ROOT / f'assets/icons/{size}.png', prefix / f'share/icons/hicolor/{size}x{size}/apps' / (APP_ID + '.png'))
    copy(ROOT / 'LICENSE', prefix / 'share/licenses' / APP_ID / 'LICENSE')
    for name in ['LICENSE', 'PROVENANCE.md']:
        copy(ROOT / 'shared/creatiator' / name,
             prefix / 'share/licenses' / APP_ID / 'creatiator' / name)
    copy(ROOT / 'docs/USING_BEZZIATOR.md', prefix / 'share/doc/bezziator/USING_BEZZIATOR.md')
    metadata = json.loads(output('cargo', 'metadata', '--offline', '--locked', '--format-version=1'))
    notices = prefix / 'share/licenses' / APP_ID / 'rust'
    inventory = []
    for package in metadata['packages']:
        if package['source'] is None:
            continue
        directory = Path(package['manifest_path']).parent
        inventory.append({key:package.get(key) for key in ['name','version','license','source']})
        for path in directory.iterdir():
            if path.is_file() and path.name.upper().startswith(('LICENSE','COPYING','NOTICE')):
                copy(path, notices / (package['name'] + '-' + package['version']) / path.name)
    notices.mkdir(parents=True, exist_ok=True)
    (notices / 'inventory.json').write_text(json.dumps(inventory, indent=2) + '\n')

def flatpak():
    tree = WORK / 'flatpak'
    fresh(tree)
    run('flatpak', 'build-init', tree, APP_ID, 'org.gnome.Sdk', 'org.gnome.Platform', BRANCH)
    payload(tree / 'files')
    run('flatpak', 'build-finish', '--command=bezziator-app', '--socket=wayland', '--socket=fallback-x11', '--share=ipc', '--device=dri', tree)
    repo=WORK/'repo'
    if not (repo/'config').exists():run('ostree',f'--repo={repo}','init','--mode=archive')
    # The workspace can have ample bytes free but less than OSTree's default 3%.
    # Change only this build-owned repository; retain an absolute 1 GB reserve.
    run('ostree',f'--repo={repo}','config','set','core.min-free-space-percent','0')
    run('ostree',f'--repo={repo}','config','set','core.min-free-space-size','1GB')
    run('flatpak', 'build-export', '--disable-sandbox', repo, tree, 'stable')
    bundle = DIST / f'Bezziator-{VERSION}-x86_64.flatpak'
    temporary = DIST / ('.bundle-' + str(time.time_ns()) + '.flatpak')
    run('flatpak', 'build-bundle', WORK / 'repo', temporary, APP_ID, 'stable', '--runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo')
    temporary.replace(bundle)
    return bundle

def appimage(sdk, tool, runtime, jobs):
    sdk_files = Path(output('flatpak', 'info', '--show-location', 'org.gnome.Sdk//' + BRANCH)) / 'files'
    appdir = WORK / 'Bezziator.AppDir'
    fresh(appdir)
    payload(appdir / 'usr')
    binaries = [str(ROOT / 'target/release/bezziator-app')]
    for name in ['glycin-image-rs', 'glycin-svg']:
        copy(sdk_files / 'libexec/glycin-loaders/2+' / name, appdir / 'usr/libexec/glycin-loaders/2+' / name)
        binaries.append('/usr/libexec/glycin-loaders/2+/' + name)
    copy(sdk_files / 'bin/bwrap', appdir / 'usr/bin/bwrap')
    binaries.append('/usr/bin/bwrap')
    deps = output('flatpak', 'build', f'--filesystem={ROOT}:ro', sdk, 'ldd', *binaries)
    (WORK / 'appimage-dependencies.txt').write_text(deps + '\n')
    if 'not found' in deps:
        raise SystemExit('SDK dependency missing')
    system = re.compile(r'^(ld-linux|lib(c|m|dl|pthread|rt|resolv|nss_[\w]+)\.so|lib(GL|EGL|GLX|GLdispatch|OpenGL|vulkan|drm|gbm))')
    for path in sorted(set(re.findall(r'=> (/usr/\S+)', deps))):
        if not system.match(Path(path).name):
            copy(sdk_files / path.removeprefix('/usr/'), appdir / 'usr/lib' / Path(path).name)
    data = WORK / 'gtk-data.tar'
    run('flatpak', 'build', f'--filesystem={WORK}', sdk, 'tar', '-chf', data, '-C', '/usr/share', 'glib-2.0/schemas', 'icons/Adwaita', 'icons/hicolor', 'mime', 'licenses')
    run('tar', '-xf', data, '-C', appdir / 'usr/share')
    # Match the bundled Fontconfig parser, while retaining installed font files.
    # Newer host conf.d syntax can be incompatible with the SDK's library.
    shutil.copytree(sdk_files / 'etc/fonts', appdir / 'usr/etc/fonts', symlinks=False,
                    ignore=shutil.ignore_patterns('*flatpak*.conf'))
    for name in ['glycin-image-rs', 'glycin-svg']:
        copy(sdk_files / 'share/glycin-loaders/2+/conf.d' / (name + '.conf'), appdir / 'usr/share/glycin-loaders/2+/conf.d' / (name + '.conf'))
    copy(ROOT / 'packaging' / (APP_ID + '.desktop'), appdir / (APP_ID + '.desktop'))
    copy(ROOT / 'assets/icons/512.png', appdir / (APP_ID + '.png'))
    (appdir / '.DirIcon').symlink_to(APP_ID + '.png')
    copy(ROOT / 'packaging/AppRun', appdir / 'AppRun')
    (appdir / 'AppRun').chmod(0o755)
    if not tool.exists():
        urllib.request.urlretrieve(TOOL_URL, tool)
    if digest(tool) != TOOL_SHA256:
        raise SystemExit('appimagetool checksum mismatch')
    tool.chmod(0o755)
    if not runtime.exists():urllib.request.urlretrieve(RUNTIME_URL,runtime)
    if digest(runtime)!=RUNTIME_SHA256 or runtime.read_bytes()[:4]!=b'\x7fELF':raise SystemExit('AppImage runtime checksum/header mismatch')
    temporary = DIST / ('.appimage-' + str(time.time_ns()) + '.AppImage')
    run(tool, '--no-appstream', '--runtime-file', runtime,
        '--mksquashfs-opt=-processors', f'--mksquashfs-opt={jobs}',
        appdir, temporary, env=dict(os.environ, ARCH='x86_64', APPIMAGE_EXTRACT_AND_RUN='1'))
    bundle = DIST / f'Bezziator-{VERSION}-x86_64.AppImage'
    temporary.replace(bundle)
    return bundle

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--appimagetool',type=Path,default=WORK/'appimagetool-x86_64.AppImage')
    parser.add_argument('--runtime-file',type=Path,default=WORK/'runtime-x86_64-20251108')
    parser.add_argument('--jobs',type=int,choices=(1,2,3,4),default=2,
                        help='bounded Cargo and AppImage compression jobs (default: 2)')
    args=parser.parse_args()
    if output('uname','-m')!='x86_64':raise SystemExit('x86_64 packaging only')
    WORK.mkdir(parents=True,exist_ok=True);DIST.mkdir(exist_ok=True)
    sdk=sdk_build(args.jobs)
    artifacts=[flatpak(),appimage(sdk,args.appimagetool,args.runtime_file,args.jobs)]
    sources={str(p.relative_to(ROOT)):digest(p) for base in ['crates','packaging','assets','shared/creatiator'] for p in sorted((ROOT/base).rglob('*')) if p.is_file()}
    sources.update({p:digest(ROOT/p) for p in ['Cargo.toml','Cargo.lock','LICENSE','docs/USING_BEZZIATOR.md']})
    symbols='\n'.join(output('objdump','-T',p) for p in (WORK/'Bezziator.AppDir').rglob('*') if p.is_file() and p.open('rb').read(4)==b'\x7fELF')
    runtime_symbols=subprocess.run(['objdump','-T',str(args.runtime_file)],capture_output=True,text=True)
    if runtime_symbols.returncode and 'not a dynamic object' not in runtime_symbols.stderr:raise SystemExit(runtime_symbols.stderr)
    symbols+='\n'+runtime_symbols.stdout
    glibc=sorted(set(re.findall(r'GLIBC_([\d.]+)',symbols)),key=lambda v:tuple(map(int,v.split('.'))))
    runtime_source=args.runtime_file.read_bytes()
    embedded_runtime=artifacts[1].read_bytes()[:len(runtime_source)]
    sections=output('readelf','-SW',args.runtime_file)
    md5=re.search(r'\.digest_md5\s+PROGBITS\s+\S+\s+(\S+)\s+(\S+)',sections)
    if md5 is None:raise SystemExit('Pinned runtime MD5 section missing')
    md5_offset,md5_size=(int(value,16) for value in md5.groups())
    normalized=bytearray(embedded_runtime)
    normalized[md5_offset:md5_offset+md5_size]=runtime_source[md5_offset:md5_offset+md5_size]
    if bytes(normalized)!=runtime_source:raise SystemExit('Output runtime differs beyond its embedded MD5 field')
    runtime_record={'source_sha256':RUNTIME_SHA256,'source':RUNTIME_URL,'output_prefix_sha256':hashlib.sha256(embedded_runtime).hexdigest(),'size':len(runtime_source),'allowed_md5_section':{'offset':md5_offset,'size':md5_size},'other_bytes_match_pinned_source':True}
    record={'version':VERSION,'app_id':APP_ID,'base_commit':output('git','rev-parse','HEAD'),'working_tree_sources_sha256':sources,'source_state':'source snapshot identified by base_commit and working_tree_sources_sha256','rust':output('rustc','--version'),'sdk_commit':output('flatpak','info','--show-commit','org.gnome.Sdk//'+BRANCH),'runtime_commit':output('flatpak','info','--show-commit','org.gnome.Platform//'+BRANCH),'minimum_glibc':glibc[-1],'appimagetool_sha256':TOOL_SHA256,'appimage_runtime':runtime_record,'artifacts':{p.name:digest(p) for p in artifacts}}
    (DIST/'build-info.json').write_text(json.dumps(record,indent=2)+'\n')
    (DIST/'SHA256SUMS').write_text(''.join(f'{digest(p)}  {p.name}\n' for p in [*artifacts,DIST/'build-info.json']))
    print(json.dumps(record['artifacts'],indent=2))
if __name__=='__main__':main()

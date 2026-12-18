"""Package the cross-builds, without including databases, certificates or dev dependencies."""
from pathlib import Path
import argparse
import hashlib
import json
import shutil
import subprocess
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "dist"
OUT.mkdir(exist_ok=True)
WIN = "x86_64-pc-windows-msvc"
LINUX = "x86_64-unknown-linux-musl"

def cargo(*args):
    return subprocess.check_output(["cargo", "--color", "never", *args], cwd=ROOT, encoding="utf-8")

def notices(package, target, out):
    names=set(cargo("tree","--locked","-p",package,"--target",target,"-e","normal","--prefix","none","--no-dedupe","--format","{p}").splitlines())
    packages=json.loads(cargo("metadata","--locked","--format-version","1","--filter-platform",target))["packages"]
    licenses={}
    with out.open("w",encoding="utf-8") as file:
        for p in packages:
            name=p["name"]+" v"+p["version"]
            if not any(n==name or n.startswith(name+" (") for n in names) or not p["source"]:
                continue
            print(name,p["license"],p["repository"] or "",file=file)
            for path in Path(p["manifest_path"]).parent.iterdir():
                if path.name.upper().startswith(("LICENSE","COPYING","NOTICE","LICENCE")) and path.is_file():
                    body=path.read_text(encoding="utf-8",errors="replace").strip()
                    licenses.setdefault(body,[]).append(name+" / "+path.name)
        for body,owners in licenses.items():
            print("\n"+"="*80,*owners,body,sep="\n",file=file)

parser=argparse.ArgumentParser()
parser.add_argument("--system", choices=("linux","windows"))
system_filter=parser.parse_args().system
archives=[]
for package,target,profile,system in [
    ("mira-client",WIN,"desktop","windows"),("mira-server",WIN,"release","windows"),
    ("mira-server",LINUX,"release","linux")]:
    if system_filter and system_filter != system:
        continue
    name=f"{package}-{system}-x64"
    folder=OUT/name
    folder.mkdir(exist_ok=True)
    exe=package+(".exe" if system=="windows" else "")
    src=ROOT/"target"/system/target/profile/exe
    shutil.copyfile(src,folder/exe)
    shutil.copyfile(ROOT/"README.md",folder/"README.md")
    notices(package,target,folder/"DEPENDENCIES.txt")
    files=[folder/exe,folder/"README.md",folder/"DEPENDENCIES.txt"]
    if package=="mira-client":
        for path in (ROOT/"notices").rglob("*"):
            if path.is_file():
                dest=folder/path.relative_to(ROOT)
                dest.parent.mkdir(exist_ok=True,parents=True)
                shutil.copyfile(path,dest)
                files.append(dest)
    if system=="windows":
        archive=OUT/(name+".zip")
        with zipfile.ZipFile(archive,"w",compression=zipfile.ZIP_DEFLATED) as z:
            for path in files:
                z.write(path,str(path.relative_to(folder)))
    else:
        archive=OUT/(name+".tar.gz")
        with tarfile.open(archive,"w:gz") as t:
            for path in files:
                info=t.gettarinfo(str(path),arcname=path.name)
                info.mode=0o755 if path.name==exe else 0o644
                with path.open("rb") as f:
                    t.addfile(info,f)
    archives.append(archive)
with (OUT/"SHA256SUMS").open("w",encoding="ascii",newline="\n") as sums:
    for item in archives:
        print(hashlib.sha256(item.read_bytes()).hexdigest(),item.name,sep="  ",file=sums)

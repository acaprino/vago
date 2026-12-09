// The suite's release build, based on acaprino/suite-ci's template. It makes release/
// from what .github/release.json says, on Windows and on Linux: in the release (release-desktop.yml, with --ci) and on
// the owner's computer (build-release.bat, which then installs release/). The keys it reads:
//   npm      the folder where `npm ci` installs the locked dependencies
//   jobs     parallel Rust jobs of the build when CARGO_BUILD_JOBS is not set (the release sets it off main)
//   build    the commands that compile, run from the repository (cmd on Windows, bash elsewhere); RELEASE_DIR
//            is the staging directory for commands that produce part of the package themselves
//   release  what is then copied into the package: "<path>" under its own name, "<path> -> <name>" under another, a
//            name ending in / being a folder; a * in the last part of a path takes every match, also none
//   exe      the program that must be in release/; with .github/scripts/installer.iss, Inno Setup 6 makes
//            release/installer/<app>-<version>-setup.exe from release/ (on Windows; required with --ci)
//   prepare  with --ci, commands run first (what the release installs or tests before the build)
//   checks   with --ci, commands that check the staged package in RELEASE_DIR before replacing release/
// Usage: node .github/scripts/build.mjs [--ci]
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readdirSync, realpathSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';

const ci = process.argv.includes('--ci');
const windows = process.platform === 'win32';
const fail = (message) => { throw new Error(message); };
const read = (...args) => {
  const result = spawnSync(process.execPath, ['.github/scripts/release.mjs', ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
  if (result.status !== 0) fail(`could not read release configuration (${args.join(' ')})`);
  return result.stdout.split(/\r?\n/).filter(Boolean);
};
const config = (key) => read('config', key);
const run = (command, env = process.env) => {
  console.log(`> ${command}`);
  const result = spawnSync(command, { env, stdio: 'inherit', shell: windows ? true : '/bin/bash' });
  if (result.status !== 0) fail(`${command} failed`);
};

const [app] = config('app');
const [version] = read('current');
const [exe] = config('exe');
const commit = spawnSync('git', ['rev-parse', '--short', 'HEAD'], { encoding: 'utf8' }).stdout?.trim() || '?';
console.log(`${app} ${version}, commit ${commit}`);

// Tauri's build scripts compile the Windows resources with rc.exe (embed-resource), whose own lookup can name an rc.exe
// that is not there: unless RC_x86_64_pc_windows_msvc is set, it is the rc.exe of the newest Windows SDK that has one.
if (windows && !process.env.RC_x86_64_pc_windows_msvc) {
  const kits = join(process.env['ProgramFiles(x86)'] ?? '', 'Windows Kits/10/bin');
  const sdk = existsSync(kits) && readdirSync(kits).filter((name) => name.startsWith('10.')).sort().reverse()
    .find((name) => existsSync(join(kits, name, 'x64/rc.exe')));
  if (sdk) process.env.RC_x86_64_pc_windows_msvc = join(kits, sdk, 'x64/rc.exe');
}

function inside(parent, child) {
  const tail = relative(parent, child);
  return tail && !isAbsolute(tail) && tail !== '..' && !tail.startsWith(`..${sep}`);
}

function assemble(destination) {
  for (const entry of config('release')) {
    const [from, to] = entry.split('->').map((part) => part.trim());
    const name = basename(from);
    const pattern = name.includes('*') && new RegExp(`^${name.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replaceAll('*', '.*')}$`);
    const sources = pattern ? (existsSync(dirname(from)) ? readdirSync(dirname(from)).filter((file) => pattern.test(file)).map((file) => join(dirname(from), file)) : []) : [from];
    for (const source of sources) {
      if (!existsSync(source)) fail(`${source} is not there`);
      const target = resolve(destination, !to ? basename(source) : to.endsWith('/') ? join(to, basename(source)) : to);
      if (!inside(destination, target)) fail(`${entry} leaves the package directory`);
      mkdirSync(dirname(target), { recursive: true });
      cpSync(source, target, { recursive: true });
    }
  }
}

function makeInstaller(source) {
  const places = [...(process.env.PATH ?? '').split(';'), ...['ProgramFiles(x86)', 'ProgramFiles', 'LOCALAPPDATA']
    .map((root) => join(process.env[root] ?? '', root === 'LOCALAPPDATA' ? 'Programs/Inno Setup 6' : 'Inno Setup 6'))];
  const iscc = places.map((place) => join(place, 'ISCC.exe')).find(existsSync);
  if (iscc) {
    const result = spawnSync(iscc, ['/Q', `/DApp=${app}`, `/DVersion=${version}`, `/DExe=${exe}`, `/DSource=${source}`,
      `/O${join(source, 'installer')}`, '.github/scripts/installer.iss'], { stdio: 'inherit' });
    if (result.status !== 0) fail('the installer was not made');
  } else if (ci) fail('Inno Setup 6 (ISCC.exe) is not there: the release needs the installer');
  else console.log('no installer: Inno Setup 6 is not there (winget install JRSoftware.InnoSetup)');
}

function build() {
  const workspace = realpathSync('.');
  const release = resolve('release');
  const target = resolve('target');
  const stage = join(target, '.release-build');
  mkdirSync(target, { recursive: true });
  if (!inside(workspace, realpathSync(target))) fail(`${target} must be inside the checkout`);
  try {
    mkdirSync(stage);
  } catch (error) {
    if (error.code === 'EEXIST') fail(`${stage} is in use or contains an interrupted build`);
    throw error;
  }
  const packageDir = join(stage, 'package');
  const backup = join(stage, 'previous');
  let keepStage = false;
  try {
    if (ci) config('prepare').forEach((command) => run(command));
    const [npm] = config('npm');
    if (npm) run(npm === '.' ? 'npm ci' : `npm ci --prefix ${npm}`);

    mkdirSync(packageDir);
    const commands = { ...process.env, RELEASE_DIR: packageDir };
    const [jobs] = config('jobs');
    const buildEnv = { ...commands };
    if (!buildEnv.CARGO_BUILD_JOBS && jobs) buildEnv.CARGO_BUILD_JOBS = jobs;
    if (buildEnv.CARGO_BUILD_JOBS) console.log(`${buildEnv.CARGO_BUILD_JOBS} parallel Rust jobs`);
    config('build').forEach((command) => run(command, buildEnv));
    assemble(packageDir);
    if (exe && !existsSync(join(packageDir, exe))) fail(`release/${exe} was not made`);
    const hasInstaller = windows && exe && existsSync('.github/scripts/installer.iss');
    if (hasInstaller) makeInstaller(packageDir);
    const generated = readdirSync(packageDir, { withFileTypes: true });
    if (!generated.length) fail('the build made no package');
    const checks = ci ? config('checks') : [];
    if (checks.length) {
      // Running a portable program can create data beside it. Only promote the untouched package.
      const checked = join(stage, 'check-package');
      cpSync(packageDir, checked, { recursive: true });
      checks.forEach((command) => run(command, { ...commands, RELEASE_DIR: checked }));
    }

    mkdirSync(release, { recursive: true });
    if (relative(join(workspace, 'release'), realpathSync(release))) fail(`${release} must be a directory in the checkout`);
    const replacements = new Map(generated.map((file) => [file.name, join(packageDir, file.name)]));
    if (hasInstaller && !replacements.has('installer')) replacements.set('installer', null);
    const fileKey = (name) => windows ? name.toLowerCase() : name;
    const existing = new Map(readdirSync(release).map((name) => [fileKey(name), name]));
    const packageNames = new Set([...replacements.keys()].map(fileKey));
    const extra = [...existing].filter(([key]) => !packageNames.has(key)).map(([, name]) => name);
    if (ci && extra.length) fail(`release/ contains files outside the package: ${extra.join(', ')}`);

    // The local batch installer copies only these names. Other files may be portable user data.
    const installFiles = join(stage, 'release-files.txt');
    if (!ci) {
      const names = generated.map((file) => file.name).filter((name) => name !== 'installer');
      writeFileSync(installFiles, `${names.join('\n')}\n`);
    }

    mkdirSync(backup);
    const saved = [];
    const promoted = [];
    try {
      for (const [name, source] of replacements) {
        const destination = join(release, name);
        const previous = join(backup, name);
        const oldName = existing.get(fileKey(name));
        if (oldName) {
          const oldPath = join(release, oldName);
          renameSync(oldPath, previous);
          saved.push([previous, oldPath]);
        }
        if (source) {
          renameSync(source, destination);
          promoted.push([destination, source]);
        }
      }
      if (!ci) renameSync(installFiles, join(target, 'release-files.txt'));
    } catch (error) {
      try {
        for (const [from, to] of promoted.reverse()) renameSync(from, to);
        for (const [from, to] of saved.reverse()) renameSync(from, to);
      } catch (rollback) {
        keepStage = true;
        fail(`could not restore the previous release: ${rollback.message}. Its files are in ${backup}; first error: ${error.message}`);
      }
      throw error;
    }

    for (const file of generated) console.log(`  ${file.name}${file.isDirectory() ? '/' : ''}`);
    console.log(`${app} ${version}: release/ is ready`);
  } finally {
    if (!keepStage) rmSync(stage, { recursive: true, force: true });
  }
}

try {
  build();
} catch (error) {
  console.error(`build: ${error.message}`);
  process.exitCode = 1;
}

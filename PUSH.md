# Pushing Ghostbook to GitHub

The repo at https://github.com/PeterJenkins98/Ghostbook is currently empty.
A deploy SSH key was generated for you — add the **public** key to the repo,
then push from a machine that has the **private** key.

## 1. Add the public key as a Deploy Key (write access)

GitHub → PeterJenkins98/Ghostbook → Settings → Deploy keys → Add deploy key

Title: `Ghostbook deploy`
Key (public):
```
ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJ+FyzXMF3vhJBOoaikGaRqXoSA++b42Zqj5tUV9yMhO ghostbook-deploy@arena
```
✅ Check **Allow write access**.

## 2. Push

From the Ghostbook folder (which already has `origin` set to
`git@github.com:PeterJenkins98/Ghostbook.git`):

```bash
# Use the private key generated for this project
ssh-add /path/to/ghostbook_deploy_key   # or: GIT_SSH_COMMAND="ssh -i /path/to/ghostbook_deploy_key"
git push -u origin main
```

> ⚠️ **Never commit the private key** (`ghostbook_deploy_key`). It is in
> `.gitignore`. Keep it on your machine only. If you lose it, generate a new
> one with `ssh-keygen -t ed25519 -C "ghostbook-deploy"`.

## 3. First Android release

After pushing, tag a release to trigger the Android workflow:

```bash
git tag v0.1.0
git push origin v0.1.0
```

GitHub Actions (`.github/workflows/android.yml`) will build the APK and
publish it as a GitHub Release. Linux/BSD are buildable via `cargo build`
but not released, per your request.

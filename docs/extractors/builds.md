# Builds: which directory each image is built from (E3.1's input)

<!-- Generated from crates/extract/src/extractors/builds.rs; edit the module docs there. -->

Every place that names both an image and its build context becomes a
`build` record (`name` is the image, `detail` the context directory):
- skaffold: `build.artifacts[]` (`image`, `context`, default `.`).
  Artifacts that only a profile adds are not built by default and are
  left out.
- GitHub Actions: `docker build -t IMAGE CONTEXT` and
  `docker buildx build` in `run:` steps, and `docker/build-push-action`
  (`context:`, `tags:`).
- docker-compose services with both `build:` and `image:`.

The image is normalised by `image_name`: no registry, tag or digest.
`${{ ... }}` and `$VAR` parts are dropped; a build whose image is all
variables is not recorded. The linker matches these against the
`image` attrs of Kubernetes workloads and the like.

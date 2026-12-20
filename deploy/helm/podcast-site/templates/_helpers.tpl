{{/* Names and shared fragments. */}}

{{- define "ps.fullname" -}}
{{- if contains .Chart.Name .Release.Name -}}
{{- .Release.Name | trunc 63 | trimSuffix "-" -}}
{{- else -}}
{{- printf "%s-%s" .Release.Name .Chart.Name | trunc 63 | trimSuffix "-" -}}
{{- end -}}
{{- end -}}

{{- define "ps.labels" -}}
app.kubernetes.io/name: {{ .Chart.Name }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Values.image.tag | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version }}
{{- end -}}

{{/* Selector labels of one component: include "ps.selector" (list . "web") */}}
{{- define "ps.selector" -}}
{{- $ := index . 0 -}}
app.kubernetes.io/name: {{ $.Chart.Name }}
app.kubernetes.io/instance: {{ $.Release.Name }}
app.kubernetes.io/component: {{ index . 1 }}
{{- end -}}

{{/* The domain, checked once: every host name of the site is derived from it. */}}
{{- define "ps.domain" -}}
{{- required "values.domain: the site's domain is required" .Values.domain -}}
{{- end -}}

{{- define "ps.hosts" -}}
{{- $hosts := prepend .Values.extraDomains (include "ps.domain" .) -}}
{{- toJson (uniq $hosts) -}}
{{- end -}}

{{- define "ps.gopherHost" -}}
{{- default (include "ps.domain" .) .Values.gopher.host -}}
{{- end -}}

{{- define "ps.tlsSecret" -}}
{{- default (printf "%s-tls" (include "ps.fullname" .)) .Values.certificate.secretName -}}
{{- end -}}

{{- define "ps.image" -}}
{{- $ := index . 0 -}}
{{- $name := index . 1 -}}
{{- /* image.tags.<name> (set by Argo CD Image Updater, e.g. latest@sha256:...) wins */ -}}
{{- $tag := default $.Values.image.tag (get ($.Values.image.tags | default dict) $name) -}}
{{- printf "%s/%s:%s" $.Values.image.registry $name $tag -}}
{{- end -}}

{{/* The web server's image: web (Caddy) or web-nginx (nginx), by web.server. */}}
{{- define "ps.webImage" -}}
{{- if eq .Values.web.server "caddy" -}}
{{- include "ps.image" (list . "web") -}}
{{- else if eq .Values.web.server "nginx" -}}
{{- include "ps.image" (list . "web-nginx") -}}
{{- else -}}
{{- fail (printf "web.server: caddy или nginx, а не %q" .Values.web.server) -}}
{{- end -}}
{{- end -}}

{{/* The claim of an audio library: (list $ "media"|"modules"|"ay" values). */}}
{{- define "ps.libraryClaim" -}}
{{- $ := index . 0 }}{{ $name := index . 1 }}{{ $v := index . 2 -}}
{{- if eq $v.type "existingClaim" -}}
{{- required (printf "values.%s.existingClaim is required with %s.type=existingClaim" $name $name) $v.existingClaim -}}
{{- else -}}
{{- printf "%s-%s" (include "ps.fullname" $) $name -}}
{{- end -}}
{{- end -}}

{{/*
An audio library volume, read-only: (list $ "media"|"modules"|"ay" values). With type csi a
PersistentVolume of a CSI driver (veloxpack csi-driver-rclone by default) and its claim;
the rclone configuration with the crypt keys is in a Secret made outside this chart (the
other libraries use media's unless they name their own).
*/}}
{{- define "ps.library" -}}
{{- $ := index . 0 }}{{ $name := index . 1 }}{{ $v := index . 2 }}
{{- if eq $v.type "csi" }}
{{- $secret := $v.csi.nodePublishSecretRef | default $.Values.media.csi.nodePublishSecretRef }}
{{- $attrs := $v.csi.volumeAttributes | default dict }}
{{- $_ := required (printf "values.%s.csi.volumeAttributes.remote is required (the rclone remote)" $name) (get $attrs "remote") }}
{{- $_ := required (printf "values.%s.csi.volumeAttributes.remotePath is required (the path in the remote)" $name) (get $attrs "remotePath") }}
---
# The {{ $name }} library through a CSI driver, read-only.
apiVersion: v1
kind: PersistentVolume
metadata:
  name: {{ include "ps.fullname" $ }}-{{ $name }}-{{ $.Release.Namespace }}
  labels:
    {{- include "ps.labels" $ | nindent 4 }}
spec:
  accessModes: [ReadOnlyMany]
  capacity:
    storage: {{ $v.size }}
  persistentVolumeReclaimPolicy: Retain
  storageClassName: ""
  claimRef:
    namespace: {{ $.Release.Namespace }}
    name: {{ include "ps.fullname" $ }}-{{ $name }}
  # FUSE is visible only to the mounting user (root on the node) without allow-other; the
  # kubelet does not hand the fsGroup of a read-only volume to the driver, so set the
  # owner here from the pods' security context.
  {{- $psc := $.Values.podSecurityContext }}
  mountOptions:
    - allow-other
    - uid={{ $psc.runAsUser }}
    - gid={{ default $psc.runAsGroup $psc.fsGroup }}
    # read-ahead per open file (rclone default 16M): every mount of a node lives in the
    # driver's single rclone process, and the buffers of concurrent streams and of the
    # generator's scan once got it OOM-killed. The player fetches ahead itself and the
    # scan reads only the file headers, so a small buffer is enough (mountOptions can
    # override it: they come later)
    - buffer-size=1M
    {{- with $v.csi.mountOptions }}
    {{- toYaml . | nindent 4 }}
    {{- end }}
    # last, so mountOptions can't override them:
    # the driver adds read-only only when the kubelet passes the readonly flag; pin it
    # so nothing can be written to the libraries whatever the volume's spec says
    - read-only
    # no file data on the node's disk: reads stream through RAM buffers only
    - vfs-cache-mode=off
  csi:
    driver: {{ $v.csi.driver }}
    volumeHandle: {{ $v.csi.volumeHandle }}
    readOnly: true
    {{- with $v.csi.volumeAttributes }}
    volumeAttributes:
      {{- toYaml . | nindent 6 }}
    {{- end }}
    {{- with $secret }}
    nodePublishSecretRef:
      name: {{ required (printf "values.%s.csi.nodePublishSecretRef.name is required" $name) .name }}
      namespace: {{ default $.Release.Namespace .namespace }}
    {{- end }}
---
apiVersion: v1
kind: PersistentVolumeClaim
metadata:
  name: {{ include "ps.fullname" $ }}-{{ $name }}
  labels:
    {{- include "ps.labels" $ | nindent 4 }}
spec:
  accessModes: [ReadOnlyMany]
  storageClassName: ""
  volumeName: {{ include "ps.fullname" $ }}-{{ $name }}-{{ $.Release.Namespace }}
  resources:
    requests:
      storage: {{ $v.size }}
{{- else if ne $v.type "existingClaim" }}
{{- fail (printf "values.%s.type: %q, expected csi or existingClaim" $name $v.type) }}
{{- end }}
{{- end -}}

{{/*
The added album libraries (values.libraries), checked and with media's defaults: a JSON
list of {id, name, values}; name is the volume's ("lib-<id>").
*/}}
{{- define "ps.libraries" -}}
{{- $out := list }}{{ $seen := dict }}
{{- if and .Values.libraries (not .Values.app.enabled) }}
{{- fail "values.libraries needs app.enabled: their files are served through the application only" }}
{{- end }}
{{- range $i, $l := .Values.libraries }}
{{- $id := toString (required (printf "values.libraries[%d].id is required" $i) $l.id) }}
{{- if not (regexMatch "^[a-z0-9-]{1,32}$" $id) }}
{{- fail (printf "values.libraries[%d].id %q: lowercase letters, digits and \"-\", up to 32" $i $id) }}
{{- end }}
{{- if or (has $id (list "media" "modules" "ay")) (hasKey $seen $id) }}
{{- fail (printf "values.libraries[%d].id %q: taken" $i $id) }}
{{- end }}
{{- $_ := set $seen $id true }}
{{- $csi := mergeOverwrite (dict "driver" $.Values.media.csi.driver "volumeHandle" (printf "%s-lib-%s" (include "ps.fullname" $) $id) "mountOptions" list "nodePublishSecretRef" dict) (deepCopy ($l.csi | default dict)) }}
{{- $v := dict "type" ($l.type | default "csi") "size" ($l.size | default $.Values.media.size) "csi" $csi "existingClaim" ($l.existingClaim | default "") }}
{{- $out = append $out (dict "id" $id "name" (printf "lib-%s" $id) "values" $v) }}
{{- end }}
{{- toJson $out }}
{{- end -}}

{{/* Pod-level settings shared by all pods. */}}
{{- define "ps.podSpec" -}}
automountServiceAccountToken: false
securityContext:
  {{- toYaml .Values.podSecurityContext | nindent 2 }}
{{- with .Values.imagePullSecrets }}
imagePullSecrets:
  {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.nodeSelector }}
nodeSelector:
  {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.tolerations }}
tolerations:
  {{- toYaml . | nindent 2 }}
{{- end }}
{{- /*
A ReadWriteOnce site volume (and the data volume, always ReadWriteOnce) is attached to
one node at a time, so every pod of the release must run on the same node. A node-local class (openebs-hostpath) pins them by
itself; a replicated one (Mayastor, Ceph RBD) doesn't, so the pods follow each other: the
first one picks the node, the rest join it, and after a node failure the group moves
together. Added to .Values.affinity.
*/}}
{{- $aff := deepCopy (.Values.affinity | default dict) }}
{{- if or (eq .Values.site.accessMode "ReadWriteOnce") (include "ps.data" .) }}
{{- $pa := get $aff "podAffinity" | default dict }}
{{- $req := get $pa "requiredDuringSchedulingIgnoredDuringExecution" | default list }}
{{- $sel := dict "app.kubernetes.io/name" .Chart.Name "app.kubernetes.io/instance" .Release.Name }}
{{- /* radiod has no volume: it goes where the dongle is reachable, the others don't follow it */}}
{{- $not := list (dict "key" "app.kubernetes.io/component" "operator" "NotIn" "values" (list "radiod")) }}
{{- $term := dict "labelSelector" (dict "matchLabels" $sel "matchExpressions" $not) "topologyKey" "kubernetes.io/hostname" }}
{{- $_ := set $pa "requiredDuringSchedulingIgnoredDuringExecution" (append $req $term) }}
{{- $_ := set $aff "podAffinity" $pa }}
{{- end }}
{{- with $aff }}
affinity:
  {{- toYaml . | nindent 2 }}
{{- end }}
{{- end -}}

{{/* The data volumes: the site (read-only unless "rw" is given), the audio library
and, when enabled, the module and ZX (AY) libraries; with "libs" (ps.volumes: the second
item, ps.mounts: the third) the added album libraries too, at /libraries/<id>. */}}
{{- define "ps.volumes" -}}
{{- $ := index . 0 -}}
- name: site
  persistentVolumeClaim:
    claimName: {{ include "ps.fullname" $ }}-site
- name: media
  persistentVolumeClaim:
    claimName: {{ include "ps.libraryClaim" (list $ "media" $.Values.media) }}
    readOnly: true
{{- if $.Values.modules.enabled }}
- name: modules
  persistentVolumeClaim:
    claimName: {{ include "ps.libraryClaim" (list $ "modules" $.Values.modules) }}
    readOnly: true
{{- end }}
{{- if $.Values.ay.enabled }}
- name: ay
  persistentVolumeClaim:
    claimName: {{ include "ps.libraryClaim" (list $ "ay" $.Values.ay) }}
    readOnly: true
{{- end }}
{{- if and (gt (len .) 1) (eq (index . 1) "libs") }}
{{- range fromJsonArray (include "ps.libraries" $) }}
- name: {{ .name }}
  persistentVolumeClaim:
    claimName: {{ include "ps.libraryClaim" (list $ .name .values) }}
    readOnly: true
{{- end }}
{{- end }}
{{- end -}}

{{- define "ps.mounts" -}}
- name: site
  mountPath: /site
  readOnly: {{ ne (index . 1) "rw" }}
- name: media
  mountPath: /media
  readOnly: true
{{- if (index . 0).Values.modules.enabled }}
- name: modules
  mountPath: /modules
  readOnly: true
{{- end }}
{{- if (index . 0).Values.ay.enabled }}
- name: ay
  mountPath: /ay
  readOnly: true
{{- end }}
{{- if and (gt (len .) 2) (eq (index . 2) "libs") }}
{{- range fromJsonArray (include "ps.libraries" (index . 0)) }}
- name: {{ .name }}
  mountPath: /libraries/{{ .id }}
  readOnly: true
{{- end }}
{{- end }}
{{- end -}}

{{/* The build's environment: the generator and the site application share it. */}}
{{- define "ps.buildEnv" -}}
- name: PODCAST_BASE_URL
  value: {{ printf "https://%s" (include "ps.domain" .) | quote }}
- name: GOPHER_HOST
  value: {{ include "ps.gopherHost" . | quote }}
- name: GOPHER_PORT
  value: {{ .Values.gopher.port | quote }}
{{- if .Values.soundfonts.enabled }}
# the player's SoundFont list (served by web from the data volume's soundfonts/)
- name: SOUNDFONTS
  value: |
    {{- range .Values.soundfonts.list }}
    {{ .file }}={{ .title }}
    {{- end }}
{{- end }}
{{- if .Values.milkdrop.enabled }}
# the player's MilkDrop plugin (its presets and textures: web, from the data volume's milkdrop/)
- name: MILKDROP_WASM
  value: /usr/share/podcast-site/milkviz.wasm
{{- end }}
{{- end -}}

{{/* The build's volumes beyond the data ones: podcasts.toml from the values. */}}
{{- define "ps.rulesMount" -}}
{{- if .Values.generator.rules -}}
- name: rules
  mountPath: /etc/podcast-site
  readOnly: true
{{- end }}
{{- end -}}

{{- define "ps.rulesVolume" -}}
{{- if .Values.generator.rules -}}
- name: rules
  configMap:
    name: {{ include "ps.fullname" . }}-rules
{{- end }}
{{- end -}}

{{/* The generator pod: a CronJob and the install-time Job share it. */}}
{{- define "ps.generatorPod" -}}
{{ include "ps.podSpec" . }}
restartPolicy: OnFailure
containers:
  - name: generator
    image: {{ include "ps.image" (list . "generator") }}
    imagePullPolicy: {{ .Values.image.pullPolicy }}
    env:
      {{- include "ps.buildEnv" . | nindent 6 }}
    securityContext:
      {{- toYaml .Values.containerSecurityContext | nindent 6 }}
    resources:
      {{- toYaml .Values.generator.resources | nindent 6 }}
    volumeMounts:
      {{- include "ps.mounts" (list . "rw") | nindent 6 }}
      {{- include "ps.rulesMount" . | nindent 6 }}
volumes:
  {{- include "ps.volumes" (list .) | nindent 2 }}
  {{- include "ps.rulesVolume" . | nindent 2 }}
{{- end -}}

{{/*
Pod annotation that changes with the volumes (the rendered storage.yaml: the media PV's
mount options, attributes and secret ref): a mount option only applies on a new mount, so
the long-running pods roll when it changes, with Helm and ArgoCD alike.
*/}}
{{- define "ps.storageChecksum" -}}
checksum/storage: {{ include (print .Template.BasePath "/storage.yaml") . | sha256sum }}
{{- end }}

{{/* Checks soundfonts.list (renders nothing): every entry becomes a file name on the
volume, a line of the download script's list and an entry in the pages. */}}
{{- define "ps.soundfontList" -}}
{{- if not .Values.soundfonts.list }}
{{- fail "values.soundfonts.list is empty: list the SoundFonts or set soundfonts.enabled=false" }}
{{- end }}
{{- $seen := dict }}
{{- range $i, $f := .Values.soundfonts.list }}
{{- $at := printf "values.soundfonts.list[%d]" $i }}
{{- if not (regexMatch "^[A-Za-z0-9_-][A-Za-z0-9._-]{0,95}\\.sf2$" (toString $f.file)) }}
{{- fail (printf "%s.file: %q, expected a plain file name ending in .sf2" $at (toString $f.file)) }}
{{- end }}
{{- if hasKey $seen $f.file }}
{{- fail (printf "%s.file: %q is listed twice" $at $f.file) }}
{{- end }}
{{- $_ := set $seen $f.file true }}
{{- if not (regexMatch "^[0-9a-fA-F]{64}$" (toString $f.sha256)) }}
{{- fail (printf "%s.sha256: expected 64 hex digits" $at) }}
{{- end }}
{{- if not (regexMatch "^https://[^\\s]+$" (toString $f.url)) }}
{{- fail (printf "%s.url: HTTPS only, without spaces" $at) }}
{{- end }}
{{- $t := toString $f.title }}
{{- if or (not $t) (gt (len $t) 60) (regexMatch "[\\x00-\\x1f\\x7f]" $t) }}
{{- fail (printf "%s.title: required, one line" $at) }}
{{- end }}
{{- end }}
{{- end -}}

{{/* Checks milkdrop.archives (renders nothing): the three archives the site needs, each
once — its name is a folder on the volume and in the web server's paths. */}}
{{- define "ps.milkdropList" -}}
{{- $seen := dict }}
{{- range $i, $a := .Values.milkdrop.archives }}
{{- $at := printf "values.milkdrop.archives[%d]" $i }}
{{- if not (has (toString $a.name) (list "original" "cream" "textures")) }}
{{- fail (printf "%s.name: %q, expected original, cream or textures" $at (toString $a.name)) }}
{{- end }}
{{- if hasKey $seen $a.name }}
{{- fail (printf "%s.name: %q is listed twice" $at $a.name) }}
{{- end }}
{{- $_ := set $seen $a.name true }}
{{- if not (regexMatch "^[0-9a-fA-F]{64}$" (toString $a.sha256)) }}
{{- fail (printf "%s.sha256: expected 64 hex digits" $at) }}
{{- end }}
{{- if not (regexMatch "^https://[^\\s]+$" (toString $a.url)) }}
{{- fail (printf "%s.url: HTTPS only, without spaces" $at) }}
{{- end }}
{{- end }}
{{- if ne (len $seen) 3 }}
{{- fail "values.milkdrop.archives: original, cream and textures are all needed (or milkdrop.enabled=false)" }}
{{- end }}
{{- end -}}

{{/* An egress rule: DNS to the cluster's DNS pods (networkPolicy.dns). */}}
{{- define "ps.dnsEgress" -}}
- to:
    - namespaceSelector:
        matchLabels:
          kubernetes.io/metadata.name: {{ .Values.networkPolicy.dns.namespace }}
      podSelector:
        matchLabels:
          {{- toYaml .Values.networkPolicy.dns.podLabels | nindent 10 }}
  ports:
    - port: 53
      protocol: UDP
    - port: 53
      protocol: TCP
{{- end -}}

{{/* An egress rule: HTTPS to public addresses only (never the cluster or local networks). */}}
{{- define "ps.publicHttpsEgress" -}}
- to:
    - ipBlock:
        cidr: 0.0.0.0/0
        except:
          - 0.0.0.0/8
          - 10.0.0.0/8
          - 100.64.0.0/10
          - 127.0.0.0/8
          - 169.254.0.0/16
          - 172.16.0.0/12
          - 192.168.0.0/16
          - 224.0.0.0/4
          - 240.0.0.0/4
  ports:
    - port: 443
      protocol: TCP
{{- end -}}

{{/*
The administrators (app.auth.admins), comma-separated: at least one, each an e-mail.
*/}}
{{- define "ps.admins" -}}
{{- $admins := .Values.app.auth.admins | default list -}}
{{- if not $admins -}}
{{- fail "app.auth.admins: укажите хотя бы один e-mail администратора (иначе админки нет ни у кого)" -}}
{{- end -}}
{{- range $a := $admins -}}
{{- if not (regexMatch "^[^@,\\s]+@[^@,\\s]+\\.[^@,\\s]+$" (toString $a)) -}}
{{- fail (printf "app.auth.admins: не e-mail: %q" (toString $a)) -}}
{{- end -}}
{{- end -}}
{{- $admins | join "," | lower -}}
{{- end }}

{{/* "true" when the release has a data volume (<release>-data): the application's
database, the SoundFonts or the MilkDrop files need it. Fails on the values it replaced, so
they are not dropped unnoticed. */}}
{{- define "ps.data" -}}
{{- if hasKey .Values.app "data" }}
{{- fail "values.app.data: теперь data (data.storageClass, data.size, data.keep) — один том для базы приложения, SoundFont'ов и MilkDrop" }}
{{- end }}
{{- range $part := list "soundfonts" "milkdrop" }}
{{- range $k := list "storageClass" "size" "accessMode" }}
{{- if hasKey (index $.Values $part) $k }}
{{- fail (printf "values.%s.%s: своего тома у %s больше нет — он на томе data (data.storageClass, data.size)" $part $k $part) }}
{{- end }}
{{- end }}
{{- end }}
{{- if or .Values.app.enabled .Values.soundfonts.enabled .Values.milkdrop.enabled }}true{{ end }}
{{- end }}

{{/* An init container that makes the data volume's folders before a container mounts one
of them (subPath): kubelet would make a missing one itself, as root, and the Jobs could not
write there. The only container that sees the whole volume besides the application. */}}
{{- define "ps.dataDirs" -}}
- name: data-dirs
  image: {{ include "ps.webImage" . }}
  imagePullPolicy: {{ .Values.image.pullPolicy }}
  command:
    - /bin/mkdir
    - -p
    {{- if .Values.soundfonts.enabled }}
    - /data/soundfonts
    {{- end }}
    {{- if .Values.milkdrop.enabled }}
    - /data/milkdrop
    {{- end }}
  securityContext:
    {{- toYaml .Values.containerSecurityContext | nindent 4 }}
  resources:
    requests: { cpu: 5m, memory: 8Mi }
    limits: { memory: 16Mi }
  volumeMounts:
    - name: data
      mountPath: /data
{{- end }}

{{/* radiod's rtl_tcp: (dict "host" … "port" … "cidr" …), checked. */}}
{{- define "ps.rtl" -}}
{{- $v := .Values.radiod -}}
{{- $rtl := required "radiod.rtl: rtl_tcp's host:port is required" $v.rtl -}}
{{- $m := regexFind "^([A-Za-z0-9.-]+):([0-9]{1,5})$" $rtl -}}
{{- if not $m -}}
{{- fail (printf "radiod.rtl: host:port (IPv4 or a name), not %q" $rtl) -}}
{{- end -}}
{{- $host := regexReplaceAll ":[0-9]+$" $rtl "" -}}
{{- $port := regexReplaceAll "^.*:" $rtl "" | int -}}
{{- $ip := regexMatch "^[0-9]{1,3}(\\.[0-9]{1,3}){3}$" $host -}}
{{- $cidr := $v.rtlCidr | default (ternary (printf "%s/32" $host) "" $ip) -}}
{{- if and .Values.networkPolicy.enabled (not $cidr) -}}
{{- fail "radiod.rtlCidr: rtl_tcp's address range is required when radiod.rtl is a host name" -}}
{{- end -}}
{{- toJson (dict "host" $host "port" $port "cidr" $cidr "name" (not $ip)) -}}
{{- end -}}

{{/* radiod.avoidNodes: a block of host names (one per line) or a list. */}}
{{- define "ps.avoidNodes" -}}
{{- $v := .Values.radiod.avoidNodes -}}
{{- $l := list -}}
{{- if kindIs "string" $v -}}
{{- range splitList "\n" $v }}{{ with trim . }}{{ $l = append $l . }}{{ end }}{{ end -}}
{{- else -}}
{{- $l = $v | default list -}}
{{- end -}}
{{- toJson $l -}}
{{- end -}}

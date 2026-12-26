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

{{/*
The site's libraries, checked: a JSON list of {id, name, type, at, claim, mount} — media,
modules and ay (those enabled), then the added ones (values.libraries). type s3: `at` is
the place in the store, <remote>:<bucket>/<path>; existingClaim: `claim` is mounted at `mount`.
*/}}
{{- define "ps.libraries" -}}
{{- $out := list }}{{ $seen := dict }}
{{- $all := list (dict "id" "media" "v" .Values.media) }}
{{- range $id := list "modules" "ay" }}
{{- $v := get $.Values $id }}
{{- if $v.enabled }}{{ $all = append $all (dict "id" $id "v" $v) }}{{ end }}
{{- end }}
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
{{- $all = append $all (dict "id" $id "added" true "v" $l) }}
{{- end }}
{{- range $all }}
{{- $v := .v }}{{ $id := .id }}
{{- $what := ternary (printf "values.libraries (%s)" $id) (printf "values.%s" $id) (hasKey . "added") }}
{{- if or (hasKey $v "csi") (eq (toString $v.type) "csi") }}
{{- fail (printf "%s: csi (тома rclone) больше нет — медиатеки читаются из S3 напрямую: type: s3 и at: <remote>:<бакет>/<путь>, Secret с rclone.conf — в storage.secrets (docs/deploy.md)" $what) }}
{{- end }}
{{- $type := $v.type | default "s3" }}
{{- $mount := ternary (printf "/libraries/%s" $id) (printf "/%s" $id) (hasKey . "added") }}
{{- $one := dict "id" $id "added" (hasKey . "added") "name" (ternary (printf "lib-%s" $id) $id (hasKey . "added")) "type" $type "mount" $mount }}
{{- if eq $type "s3" }}
{{- if not $.Values.app.enabled }}
{{- fail (printf "%s: type s3 needs app.enabled: the application reads S3 and sends the files" $what) }}
{{- end }}
{{- $at := toString (required (printf "%s.at is required: <remote>:<bucket>/<path>" $what) $v.at) }}
{{- if not (regexMatch "^[^/:]+:[^/]" $at) }}
{{- fail (printf "%s.at: %q, expected <remote>:<bucket>/<path>" $what $at) }}
{{- end }}
{{- $_ := set $one "at" $at }}
{{- else if eq $type "existingClaim" }}
{{- $_ := set $one "claim" (required (printf "%s.existingClaim is required with type existingClaim" $what) $v.existingClaim) }}
{{- $_ := set $one "at" $mount }}
{{- else }}
{{- fail (printf "%s.type: %q, expected s3 or existingClaim" $what $type) }}
{{- end }}
{{- $out = append $out $one }}
{{- end }}
{{- toJson $out }}
{{- end -}}

{{/* Whether any library is in S3 (non-empty: yes). */}}
{{- define "ps.s3" -}}
{{- range fromJsonArray (include "ps.libraries" .) }}{{ if eq .type "s3" }}yes{{ end }}{{ end -}}
{{- end -}}

{{/* Where the Secrets with the rclone.conf files are mounted, a file each. */}}
{{- define "ps.rcloneConf" -}}/etc/rclone{{- end -}}

{{/* The socket the application gives gopherd the libraries' files by, in the site volume. */}}
{{- define "ps.filesSocket" -}}/site/run/files.sock{{- end -}}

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
{{- $term := dict "labelSelector" (dict "matchLabels" $sel) "topologyKey" "kubernetes.io/hostname" }}
{{- $_ := set $pa "requiredDuringSchedulingIgnoredDuringExecution" (append $req $term) }}
{{- $_ := set $aff "podAffinity" $pa }}
{{- end }}
{{- with $aff }}
affinity:
  {{- toYaml . | nindent 2 }}
{{- end }}
{{- end -}}

{{/* A pod's volumes: the site, and with "libs" (the second item) the libraries that are
claims (those in S3 have none). ps.mounts: the mode of the site's ("rw" or "ro"), then "libs". */}}
{{- define "ps.volumes" -}}
{{- $ := index . 0 -}}
- name: site
  persistentVolumeClaim:
    claimName: {{ include "ps.fullname" $ }}-site
{{- if and (gt (len .) 1) (eq (index . 1) "libs") }}
{{- range fromJsonArray (include "ps.libraries" $) }}
{{- if .claim }}
- name: {{ .name }}
  persistentVolumeClaim:
    claimName: {{ .claim }}
    readOnly: true
{{- end }}
{{- end }}
{{- end }}
{{- end -}}

{{- define "ps.mounts" -}}
- name: site
  mountPath: /site
  readOnly: {{ ne (index . 1) "rw" }}
{{- if and (gt (len .) 2) (eq (index . 2) "libs") }}
{{- range fromJsonArray (include "ps.libraries" (index . 0)) }}
{{- if .claim }}
- name: {{ .name }}
  mountPath: {{ .mount }}
  readOnly: true
{{- end }}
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
      {{- include "ps.mounts" (list . "rw" "libs") | nindent 6 }}
      {{- include "ps.rulesMount" . | nindent 6 }}
volumes:
  {{- include "ps.volumes" (list . "libs") | nindent 2 }}
  {{- include "ps.rulesVolume" . | nindent 2 }}
{{- end -}}

{{/* Pod annotation that changes with the libraries and where they are read from: the pods
roll then. (Not with what a Secret holds: restart the application after changing one.) */}}
{{- define "ps.storageChecksum" -}}
checksum/storage: {{ printf "%s %s" (include "ps.libraries" .) (toJson .Values.storage) | sha256sum }}
{{- end -}}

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

{{/* "true" when the application checks the database's certificate (app.database.caSecret). */}}
{{- define "ps.databaseCa" -}}
{{- if and .Values.app.auth.enabled .Values.app.database.caSecret.name }}true{{ end -}}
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

{{/* A service of the cluster the application asks: (list . <the values' name> <its values: url,
namespace> <what it is>) → (dict "url" … "port" …), checked; empty when off. */}}
{{- define "ps.peer" -}}
{{- $root := index . 0 }}{{ $name := index . 1 }}{{ $v := index . 2 | default dict }}{{ $what := index . 3 -}}
{{- with $v.url -}}
{{- if not (regexMatch "^http://[A-Za-z0-9.-]+(:[0-9]{1,5})?/?$" .) -}}
{{- fail (printf "%s.url: http://<host>[:<port>] of %s, not %q" $name $what .) -}}
{{- end -}}
{{- if and $root.Values.networkPolicy.enabled (not $v.namespace) -}}
{{- fail (printf "%s.namespace: %s's namespace is required for the network policy" $name $what) -}}
{{- end -}}
{{- $port := regexFind ":[0-9]+" (trimPrefix "http://" .) | trimPrefix ":" | default "80" | int -}}
{{- toJson (dict "url" (trimSuffix "/" .) "port" $port) -}}
{{- else -}}
{}
{{- end -}}
{{- end -}}

{{/* The network policy that lets the application reach it: (list . <values' name> <values>
<what it is> <the policy's name>). */}}
{{- define "ps.peerPolicy" -}}
{{- $root := index . 0 }}{{ $name := index . 1 }}{{ $v := index . 2 }}{{ $what := index . 3 -}}
{{- $peer := fromJson (include "ps.peer" (list $root $name $v $what)) }}
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata:
  name: {{ include "ps.fullname" $root }}-{{ index . 4 }}
  labels:
    {{- include "ps.labels" $root | nindent 4 }}
spec:
  podSelector:
    matchLabels:
      {{- include "ps.selector" (list $root "app") | nindent 6 }}
  policyTypes: [Egress]
  egress:
    - to:
        - namespaceSelector:
            matchLabels:
              kubernetes.io/metadata.name: {{ $v.namespace | quote }}
          podSelector:
            matchLabels:
              {{- required (printf "%s.podLabels: the labels of %s's pods are required" $name $what) $v.podLabels | toYaml | nindent 14 }}
      ports:
        - port: {{ $peer.port }}
          protocol: TCP
    {{- include "ps.dnsEgress" $root | nindent 4 }}
{{- end -}}

{{/* app.live: radiod; app.metrics.prometheus: where the storage page's history is. */}}
{{- define "ps.live" -}}
{{- include "ps.peer" (list . "app.live" .Values.app.live "radiod") -}}
{{- end -}}
{{- define "ps.prometheus" -}}
{{- include "ps.peer" (list . "app.metrics.prometheus" .Values.app.metrics.prometheus "Prometheus") -}}
{{- end -}}

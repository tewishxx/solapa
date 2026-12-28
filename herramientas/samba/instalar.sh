# Se ejecuta dentro de la VM: limactl shell samba sudo sh -s < instalar.sh
# Lee la contraseña de /nas/.pw y borra ese archivo al terminar.

set -e
apk add -q samba-server samba-common-tools iproute2-tc iptables
id lector >/dev/null 2>&1 || adduser -D -H lector
id sinpermiso >/dev/null 2>&1 || adduser -D -H sinpermiso
mkdir -p /srv/privado; chmod 700 /srv/privado
cat > /etc/samba/smb.conf <<'C'
[global]
  server role = standalone server
  server min protocol = SMB2_10
  map to guest = never
  log level = 1
  load printers = no
  disable spoolss = yes
[comics]
  path = /nas
  read only = yes
  valid users = lector sinpermiso
  force user = root
[privado]
  path = /srv/privado
  read only = yes
  valid users = lector
[cifrado]
  path = /nas
  read only = yes
  valid users = lector
  force user = root
  smb encrypt = required
C
PW=$(cat /nas/.pw)
printf '%s\n%s\n' "$PW" "$PW" | smbpasswd -s -a lector
printf '%s\n%s\n' "$PW" "$PW" | smbpasswd -s -a sinpermiso
rm -f /nas/.pw
rc-update add samba default || true
rc-service samba restart
smbd -V

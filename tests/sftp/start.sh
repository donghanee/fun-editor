#!/bin/sh
set -eu
ssh-keygen -A >/dev/null
printf 'tester:%s\n' "$(cat /run/fixture/password)" | chpasswd
install -d -o tester -g tester -m 0700 /home/tester/.ssh
install -o tester -g tester -m 0600 /run/fixture/id.pub /home/tester/.ssh/authorized_keys
mkdir -p /fixture/locked
printf 'original' > /fixture/document.txt
printf 'unchanged' > /fixture/locked/file
chown tester:tester /fixture /fixture/document.txt
chmod 0640 /fixture/document.txt
chmod 0555 /fixture/locked
exec /usr/sbin/sshd -D -e -o HostKey=/etc/ssh/ssh_host_ed25519_key -o PasswordAuthentication=yes -o PermitRootLogin=no

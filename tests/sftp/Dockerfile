FROM debian:bookworm-slim
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends openssh-server git && rm -rf /var/lib/apt/lists/* /etc/ssh/ssh_host_* && useradd -m tester && mkdir -p /run/sshd
COPY start.sh /usr/local/bin/start-fixture
ENTRYPOINT ["/bin/sh", "/usr/local/bin/start-fixture"]

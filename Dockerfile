FROM docker.friedmicro-lab.org/base-slim
ARG ARTIFACT_PREFIX=""
ADD http://venom-artifacts.s3.friedmicro-lab.org/${ARTIFACT_PREFIX}ironcalcdump/service/artifact.tar.gz /artifact.tar.gz
RUN tar xzf /artifact.tar.gz -C / && rm /artifact.tar.gz && mv /ironcalc-dump /usr/local/bin/ironcalc-dump
EXPOSE 8000
ENTRYPOINT ["/usr/local/bin/ironcalc-dump"]

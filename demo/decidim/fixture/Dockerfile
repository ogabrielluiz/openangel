FROM ruby:3.4.7-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
    libicu-dev libpq-dev libvips42 postgresql-15 && rm -rf /var/lib/apt/lists/*
RUN MAKEFLAGS=-j2 gem install --no-document decidim -v 0.32.3

ENV PATH="/usr/lib/postgresql/15/bin:${PATH}" RAILS_ENV=test DATABASE_URL="postgresql:///postgres?host=/tmp"
USER postgres
WORKDIR /var/lib/postgresql
RUN mkdir -p config db/migrate log tmp && \
    echo 'Rails.application.routes.draw { mount Decidim::Core::Engine => "/" }' > config/routes.rb
COPY boot.rb square.rb proposals.graphql ./
CMD initdb -D /tmp/data --auth-local=peer --auth-host=reject --no-locale -E UTF8 >/dev/null && \
    pg_ctl -D /tmp/data -o "-k /tmp -h ''" -l /tmp/pg.log start >/dev/null && \
    exec ruby square.rb

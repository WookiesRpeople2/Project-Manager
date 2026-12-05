# syntax=docker/dockerfile:1

FROM node:26-bookworm AS builder
WORKDIR /app
RUN npm install --global pnpm@12.23.0
COPY package.json pnpm-workspace.yaml pnpm-lock.yaml tsconfig.base.json ./
COPY apps/frontend/package.json apps/frontend/
COPY packages/openapi-codegen/package.json packages/openapi-codegen/
COPY scripts/ scripts/
RUN pnpm install --frozen-lockfile --filter "@project-manager/frontend..."
COPY apps/frontend apps/frontend
COPY packages packages
RUN pnpm --filter "@project-manager/frontend" run build

FROM nginx:1.31-alpine
COPY apps/frontend/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=builder /app/apps/frontend/dist /usr/share/nginx/html
EXPOSE 80
HEALTHCHECK --interval=15s --timeout=3s --retries=5 CMD wget -qO- http://127.0.0.1/ || exit 1

FROM node:20-alpine
ENV PAYMENT_API_TOKEN=ROSETTA-CANARY-dockerfile
WORKDIR /app
COPY package.json ./
RUN npm install
COPY src ./src
COPY proto ./proto
RUN npm run build
# 9090: gRPC Charge API; 8080: Stripe webhooks (exposed through the Ingress)
EXPOSE 9090 8080
CMD ["node", "dist/index.js"]

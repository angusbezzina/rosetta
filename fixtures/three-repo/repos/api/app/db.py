import os

from psycopg_pool import ConnectionPool

# Production: Neon, e.g. postgres://inkwell:***@ep-example-123.us-east-2.aws.neon.tech/inkwell
pool = ConnectionPool(os.environ["DATABASE_URL"], min_size=1, max_size=10)

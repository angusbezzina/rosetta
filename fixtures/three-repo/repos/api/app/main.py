import os

from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware

from app.routes import issues, subscribers

app = FastAPI(title="Inkwell API")
app.add_middleware(
    CORSMiddleware,
    allow_origins=os.environ.get("CORS_ORIGINS", "http://localhost:3000").split(","),
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)
app.include_router(issues.router, prefix="/v1")
app.include_router(subscribers.router, prefix="/v1")


@app.get("/healthz")
def healthz() -> dict:
    return {"ok": True}

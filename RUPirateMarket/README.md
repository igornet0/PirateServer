# TGMarket — Demo E-Commerce Marketplace

> **DEMO VERSION** — All products, prices, orders, users, and payment transactions are fictional and created for demonstration purposes only. No real purchases, payments, or financial transactions are processed.

TGMarket is a premium-quality demo marketplace showcasing modern full-stack architecture with a dark luxury UI.

## Tech Stack

| Layer | Technologies |
|-------|-------------|
| Backend | Rust, Axum, SQLx, PostgreSQL, JWT, Argon2, Validator, Tracing, OpenAPI |
| Frontend | React, TypeScript, Vite, React Router, Zustand, TanStack Query, Tailwind CSS, Framer Motion, Axios, React Hook Form, Zod |
| Infrastructure | Docker, Docker Compose, Nginx |

## Architecture

- **Clean Architecture** with Repository Pattern and Service Layer
- **Dependency Injection** via `AppState`
- Modular route handlers, DTOs, middleware (auth, rate limiting)
- Secure headers, CORS, input validation, SQL injection protection via SQLx

## Quick Start (Docker)

```bash
cd RUPirateMarket
docker compose up --build
```

- Frontend: http://localhost:5173
- Backend API: http://localhost:8080
- OpenAPI spec: http://localhost:8080/api-docs/openapi.json
- PostgreSQL: localhost:5433

## Local Development

### Prerequisites

- Rust 1.83+
- Node.js 20+
- PostgreSQL 16+

### Database

```bash
docker compose up db -d
```

### Backend

```bash
cd backend
cp ../.env.example .env
cargo run
```

### Frontend

```bash
cd frontend
npm install
npm run dev
```

## Demo Accounts

| Role | Email | Password |
|------|-------|----------|
| Admin | admin@tgmarket.demo | DemoAdmin123! |
| User | user@tgmarket.demo | DemoAdmin123! |

## API Endpoints

### Authentication
- `POST /api/auth/register` — Register
- `POST /api/auth/login` — Login
- `POST /api/auth/logout` — Logout

### Products
- `GET /api/products` — List (search, filter, sort, pagination)
- `GET /api/products/:id` — Detail
- `POST /api/products` — Create (admin)
- `PUT /api/products/:id` — Update (admin)
- `DELETE /api/products/:id` — Delete (admin)

### Categories, Orders, Users, Cart, Reviews, Wishlist, Notifications
Full CRUD endpoints available. See OpenAPI spec at `/api-docs/openapi.json`.

### Admin
- `GET /api/admin/dashboard` — Statistics

## Features

- Home page with hero, featured products, categories, testimonials, FAQ
- Product catalog with search, filtering, sorting, pagination
- Product detail with reviews, related products, recently viewed
- Shopping cart and demo checkout (Demo Visa / MasterCard / Crypto)
- User authentication with JWT
- Wishlist, notifications, dark/light theme toggle
- Admin panel: dashboard, products, categories, orders, users

## Project Structure

```
RUPirateMarket/
├── backend/
│   ├── src/
│   │   ├── api/          # Routes, DTOs, middleware
│   │   ├── domain/       # Models
│   │   ├── repositories/ # Data access
│   │   ├── services/     # Business logic
│   │   └── config.rs
│   └── migrations/
├── frontend/
│   └── src/
│       ├── api/
│       ├── components/
│       ├── layouts/
│       ├── pages/
│       └── store/
├── docker-compose.yml
└── README.md
```

## Security

- JWT authentication with server-side session tracking
- Argon2 password hashing
- Rate limiting (100 req/min per IP)
- Input validation (Validator + Zod)
- Secure HTTP headers (X-Content-Type-Options, X-Frame-Options, Referrer-Policy)
- Demo notice header on all API responses

## License

Demonstration project only. Not for production use with real payments.

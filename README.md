# trunk-v2

CocoaPods Trunk, but make it rust, because Ruby 4.0.0 broke me.

Database migrations need to be ran via Humus, which is hard to install on an
Apple Silicon machine due to dependency versions, hacking around the Gemfile
(removing Flounder, then bundle updating) gets enough working to `rake
db:create` and `rake db:migrate` for testing/development.

SQLx needs the DATABASE_URL to be available at compile time to do type checking,
so not sure how to deploy this if we decide to do so yet.

## Usage


```bash
# Build
cargo build

# Run all tests (requires test database)
DATABASE_URL=postgres://localhost/trunk_cocoapods_org_development cargo test

# Run the development server
cargo run
```


# iron-calc-dump
A persistent API for getting ironcalc data from a self hosted instance. Also includes caching to MariaDB.

Do note this is highly experimental and likely to break in the future as the ironcalc team makes changes. The API this uses isn't even listed in the README rather it is pulled from the source code directly.

The intent of this service is for pulling sources of information of self hosted [ironcalc](https://www.ironcalc.com/) instances for use in data analysis purposes.

## How it works
Service reaches out to ironcalc and gets all sheets then pulls the data for each one, processes the binary data, writes it to the DB, and then returns the respective data based upon what was returned

## Setup
Set the following ENV variables: IRONCALC_URL, DATABASE_URL (this is a DSN). Build and deploy with `cargo build .`.

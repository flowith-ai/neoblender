                // Diagnostic overlay only. The full frame fence and OIDN have already retired.
                // Preserve the three exact input planes. Never encode or submit additional work.
                if offset == 0 && std::env::var_os("NB_STAN3_TEST_COUNTS").is_some() {
                    let prefix = std::env::var("NB_DUMP_AOV").map_err(|e| e.to_string())?;
                    let (albedo, normal) = aux.as_ref().ok_or("missing camera guides")?;
                    let (map, ..) = estimate.as_ref().ok_or("missing adaptive counts")?;
                    let n = (w * h) as usize;
                    let counts = unsafe { std::slice::from_raw_parts(map.contents().as_ptr().cast::<u32>(), n) };
                    let mut samples = Vec::with_capacity(2 * n);
                    for &v in counts {
                        let k = u16::try_from(v).map_err(|_| "invalid sample count")?;
                        samples.extend_from_slice(&k.to_le_bytes());
                    }
                    let mut data = Vec::with_capacity(8 + 36 * n);
                    data.extend_from_slice(&w.to_le_bytes());
                    data.extend_from_slice(&h.to_le_bytes());
                    for plane in [guided.as_deref().unwrap_or(&color), albedo.as_slice(), normal.as_slice()] {
                        if plane.len() != n {
                            return Err("incomplete input plane".into());
                        }
                        for v in plane.iter().flatten() {
                            data.extend_from_slice(&v.to_le_bytes());
                        }
                    }
                    for (ext, bytes) in [("samples", samples), ("aov", data)] {
                        std::fs::File::create_new(format!("{prefix}.{ext}"))
                            .and_then(|mut f| f.write_all(&bytes))
                            .map_err(|e| e.to_string())?;
                    }
                }

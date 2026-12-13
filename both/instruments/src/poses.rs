// Written by scripts/modeles-instruments.py from src/poses/*.json: don't edit.

pub static FILES: [&str; 7] = [
    r##"{
  "anchor": "head",
  "notes_from": [
    [8, 8, 19.5]
  ],
  "place": {
    "translation": [0, 0, 0],
    "rotation": [8, 0, 0],
    "scale": [1, 1, 1]
  },
  "follow_head": true,
  "fingering": {
    "harmonics": [46, 58, 65, 70, 74, 77, 82],
    "valves": [
      [],
      [2],
      [1],
      [1, 2],
      [2, 3],
      [1, 3],
      [1, 2, 3]
    ]
  },
  "arms": {
    "right": {
      "rest": [-120, -33, 0],
      "beat": [4, 0, 0],
      "sway": [1.5, 0, 0]
    },
    "left": {
      "rest": [-106, 28, 0],
      "sway": [1.5, 0, 0]
    }
  },
  "parts": {
    "valve1": {
      "pivot": [8, 8, 8],
      "valve1": {
        "translation": [0, -0.5, 0]
      }
    },
    "valve2": {
      "pivot": [8, 8, 8],
      "valve2": {
        "translation": [0, -0.5, 0]
      }
    },
    "valve3": {
      "pivot": [8, 8, 8],
      "valve3": {
        "translation": [0, -0.5, 0]
      }
    }
  },
  "display": {
    "third_person": {
      "rotation": [70, 180, 0],
      "translation": [0, -4.5, 1.6],
      "scale": [1, 1, 1]
    },
    "first_person": {
      "rotation": [10, -150, 0],
      "translation": [3.5, 1, 4],
      "scale": [1, 1, 1]
    },
    "first_person_playing": {
      "rotation": [-4, 180, 0],
      "translation": [-9, 3.2, 6.7],
      "scale": [1, 1, 1]
    }
  }
}"##,
    r##"{
  "anchor": "head",
  "notes_from": [
    [12.6, 8.4, 20]
  ],
  "place": {
    "translation": [0, 0, 0],
    "rotation": [12, 0, 0],
    "scale": [1, 1, 1]
  },
  "follow_head": true,
  "fingering": {
    "harmonics": [34, 46, 53, 58, 62, 65, 70, 72, 74, 77]
  },
  "arms": {
    "right": {
      "rest": [-108.5, -33.5, 0],
      "slide": [9, 9.5, 0],
      "sway": [1.5, 0, 0]
    },
    "left": {
      "rest": [-108.5, 22, 0],
      "sway": [1.5, 0, 0]
    }
  },
  "parts": {
    "slide": {
      "pivot": [8, 8, 8],
      "slide": {
        "translation": [0, 0, 3.5]
      }
    }
  },
  "display": {
    "third_person": {
      "rotation": [200, 0, 0],
      "translation": [0, 0, 4],
      "scale": [1, 1, 1]
    },
    "first_person": {
      "rotation": [20, -140, 0],
      "translation": [4, -2, 1],
      "scale": [1, 1, 1]
    },
    "first_person_playing": {
      "rotation": [-8, 180, 0],
      "translation": [-9, 2, 6.7],
      "scale": [1, 1, 1]
    }
  }
}"##,
    r##"{
  "anchor": "body",
  "notes_from": [
    [0.6, 12.5, 13]
  ],
  "place": {
    "translation": [0, 0, 0],
    "rotation": [0, 0, 0],
    "scale": [1, 1, 1]
  },
  "follow_head": false,
  "fingering": {
    "harmonics": [34, 46, 53, 58, 62, 65, 70],
    "valves": [
      [],
      [2],
      [1],
      [1, 2],
      [2, 3],
      [1, 3],
      [1, 2, 3]
    ]
  },
  "arms": {
    "right": {
      "rest": [-96, -27, 0],
      "beat": [3, 0, 0],
      "sway": [1, 0, 0]
    },
    "left": {
      "rest": [-54, 33, 0],
      "sway": [1, 0, 0]
    }
  },
  "parts": {
    "mouthpiece": {
      "follows": "head"
    },
    "valve1": {
      "pivot": [8, 8, 8],
      "valve1": {
        "translation": [0, -0.5, 0]
      }
    },
    "valve2": {
      "pivot": [8, 8, 8],
      "valve2": {
        "translation": [0, -0.5, 0]
      }
    },
    "valve3": {
      "pivot": [8, 8, 8],
      "valve3": {
        "translation": [0, -0.5, 0]
      }
    }
  },
  "display": {
    "third_person": {
      "rotation": [72, 90, 0],
      "translation": [-1, 1.3, 4],
      "scale": [1, 1, 1]
    },
    "first_person": {
      "rotation": [10, 215, 0],
      "translation": [3, 0, 1],
      "scale": [1, 1, 1]
    },
    "first_person_playing": {
      "rotation": [15, 180, 0],
      "translation": [-8, 1.5, 7],
      "scale": [1, 1, 1]
    }
  }
}"##,
    r##"{
  "anchor": "body",
  "notes_from": [
    [8.5, 24.0, 14.2]
  ],
  "place": {
    "translation": [0, 0, 0],
    "rotation": [0, 0, 0],
    "scale": [1, 1, 1]
  },
  "follow_head": false,
  "worn_when_held": true,
  "fingering": {
    "harmonics": [34, 41, 46, 50, 53, 56, 58, 62],
    "valves": [
      [],
      [2],
      [1],
      [1, 2],
      [2, 3],
      [1, 3],
      [1, 2, 3]
    ]
  },
  "arms": {
    "right": {
      "rest": [-58, -10, 0],
      "beat": [3, 0, 0],
      "sway": [1.5, 0, 0]
    },
    "left": {
      "rest": [-50, 0, 0],
      "sway": [1.5, 0, 0]
    }
  },
  "parts": {
    "mouthpiece": {
      "follows": "head",
      "pivot": [7.2, 7.4, 13.2],
      "rest": {
        "translation": [0, 0, 0],
        "rotation": [130, 0, 0]
      },
      "playing": {
        "translation": [0, 0, 0],
        "rotation": [-130, 0, 0]
      }
    },
    "valve1": {
      "pivot": [8, 8, 8],
      "valve1": {
        "translation": [0, -0.5, 0]
      }
    },
    "valve2": {
      "pivot": [8, 8, 8],
      "valve2": {
        "translation": [0, -0.5, 0]
      }
    },
    "valve3": {
      "pivot": [8, 8, 8],
      "valve3": {
        "translation": [0, -0.5, 0]
      }
    }
  },
  "display": {
    "third_person": {
      "rotation": [90, 180, 0],
      "translation": [-5.6, 4.5, -3.6],
      "scale": [0.6, 0.6, 0.6]
    },
    "first_person": {
      "rotation": [0, 180, 0],
      "scale": [1, 1, 1],
      "translation": [-8.96, 3.82, 8.02]
    },
    "first_person_playing": {
      "rotation": [0, 180, 0],
      "scale": [1, 1, 1],
      "translation": [-8.96, 3.82, 8.02]
    }
  }
}"##,
    r##"{
  "anchor": "body",
  "notes_from": [
    [4.03, 2.23, 16.05]
  ],
  "place": {
    "translation": [0, 0, 0],
    "rotation": [0, 0, 0],
    "scale": [1, 1, 1]
  },
  "follow_head": false,
  "fingering": {
    "harmonics": [56, 63, 70, 77, 84],
    "valves": [
      [],
      [1],
      [1],
      [1],
      [1, 2],
      [1, 2],
      [1, 2, 3]
    ]
  },
  "arms": {
    "right": {
      "rest": [-53, -26, 0],
      "beat": [2, 0, 0],
      "valve2": [-3, 0, 0],
      "sway": [1, 0, 0]
    },
    "left": {
      "rest": [-80, 43, 0],
      "valve1": [-3, 0, 0],
      "sway": [1, 0, 0]
    }
  },
  "parts": {
    "mouthpiece": {
      "follows": "head"
    },
    "strap": {
      "follows": "body"
    },
    "left_keys": {
      "pivot": [8, 8, 8],
      "valve1": {
        "translation": [-0.185, 0.048, -0.06]
      }
    },
    "right_keys": {
      "pivot": [8, 8, 8],
      "valve2": {
        "translation": [-0.185, 0.048, -0.06]
      }
    },
    "low_keys": {
      "pivot": [8, 8, 8],
      "valve3": {
        "translation": [-0.231, 0.06, -0.075]
      }
    }
  },
  "display": {
    "third_person": {
      "rotation": [72, 180, 0],
      "translation": [-6, 0.3, 9.8],
      "scale": [1, 1, 1]
    },
    "first_person": {
      "rotation": [0, -20, -10],
      "translation": [2.5, 6.5, -8],
      "scale": [1, 1, 1]
    },
    "first_person_playing": {
      "rotation": [25, 180, 0],
      "translation": [-9, 0.5, 4],
      "scale": [1, 1, 1]
    }
  }
}"##,
    r##"{
  "anchor": "body",
  "notes_from": [
    [9.48, -0.97, 11.82]
  ],
  "place": {
    "translation": [0, 0, 0],
    "rotation": [0, 0, 0],
    "scale": [1, 1, 1]
  },
  "follow_head": false,
  "worn_when_held": true,
  "arms": {
    "right": {
      "rest": [-49, -16, 0],
      "playing": [-16, 15, 0],
      "beat_right": [20, 0, 0]
    },
    "left": {
      "rest": [-56, -3, -5],
      "playing": [-9, -13, 5],
      "beat_left": [20, 0, 0]
    }
  },
  "parts": {
    "sling": {
      "follows": "body"
    },
    "stick_right": {
      "follows": "right_arm"
    },
    "stick_left": {
      "follows": "left_arm"
    }
  },
  "display": {
    "third_person": {
      "rotation": [90, 0, 0],
      "translation": [0, 1, 7.5],
      "scale": [0.8, 0.8, 0.8]
    },
    "first_person": {
      "rotation": [12, 185, -6],
      "translation": [-13, 8.5, -1],
      "scale": [1, 1, 1]
    },
    "first_person_playing": {
      "rotation": [12, 185, -6],
      "translation": [-11.5, 10, 0],
      "scale": [1, 1, 1]
    }
  }
}"##,
    r##"{
  "anchor": "body",
  "notes_from": [
    [3.4, 1.5, 15],
    [12.6, 1.5, 15]
  ],
  "place": {
    "translation": [0, 0, 0],
    "rotation": [0, 0, 0],
    "scale": [1, 1, 1]
  },
  "follow_head": false,
  "worn_when_held": true,
  "arms": {
    "right": {
      "rest": [-16, 10, 0],
      "playing": [-17, 4, 0],
      "beat_right": [0, -13, 0]
    },
    "left": {
      "rest": [-16, -10, 0],
      "playing": [-17, -4, 0],
      "beat_left": [0, 13, 0]
    }
  },
  "parts": {
    "straps": {
      "follows": "body"
    },
    "mallet_right": {
      "follows": "right_arm",
      "modelled_at": [-33, 14, 0]
    },
    "mallet_left": {
      "follows": "left_arm",
      "modelled_at": [-33, -14, 0]
    }
  },
  "display": {
    "third_person": {
      "rotation": [90, 0, 0],
      "translation": [3, 1, 0],
      "scale": [0.5, 0.5, 0.5]
    },
    "first_person": {
      "rotation": [0, 180, 0],
      "translation": [-9, 0, 4],
      "scale": [1, 1, 1]
    },
    "first_person_playing": {
      "rotation": [30, 180, 0],
      "translation": [-9, 2, -6],
      "scale": [1, 1, 1]
    }
  }
}"##,
];
